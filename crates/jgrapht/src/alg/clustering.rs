// (C) Copyright 2003-2026, by Barak Naveh and JGraphT Contributors.
// Rust port (C) Copyright 2026, by Dimitrios Michail and jgrapht-rs Contributors.
//
// See the CONTRIBUTORS.md file distributed with this work for additional
// information regarding copyright ownership.
//
// This program and the accompanying materials are made available under the
// terms of the Eclipse Public License 2.0 which is available at
// http://www.eclipse.org/legal/epl-2.0, or the GNU Lesser General Public
// License v2.1 or later which is available at
// http://www.gnu.org/licenses/old-licenses/lgpl-2.1-standalone.html.
//
// SPDX-License-Identifier: EPL-2.0 OR LGPL-2.1-or-later

//! Graph clustering and community detection.
//!
//! # Which algorithm?
//!
//! | You want | Use | Notes |
//! |---|---|---|
//! | communities, fast, any size | [`label_propagation`] | randomised; takes an `Rng` |
//! | communities by modularity | [`GreedyModularityAlgorithm`] | deterministic; [`NaiveGreedyModularityAlgorithm`] is the simple reference version |
//! | `k` clusters by removing the edges with the highest betweenness | [`GirvanNewmanClustering`] | slow on large graphs |
//! | exactly `k` clusters from a spanning tree | [`k_spanning_tree_clustering`], [`KSpanningTreeClustering`] | |
//! | overlapping communities (a vertex may be in several) | [`OverlappingClustering`] | merges the friendship groups of every vertex's egonet; isolated vertices are not clustered |
//! | to score a given clustering | [`UndirectedModularityMeasurer`] | modularity of a partition |

use super::spanning::kruskal;
use super::util::Indexed;
use crate::graph::Graph;
use crate::graph::IncidenceGraph;
use crate::graph::OutgoingGraph;
use crate::util::UnionFind;
use crate::{GraphError, Result};
use rand::Rng;
use rand::seq::SliceRandom;
use std::borrow::Borrow;
use std::collections::HashMap;

fn groups<G: Graph>(ix: &Indexed<'_, G>, label: &[usize]) -> Vec<Vec<G::Vertex>> {
    let mut by: HashMap<usize, Vec<usize>> = HashMap::new();
    for (v, &l) in label.iter().enumerate() {
        by.entry(l).or_default().push(v);
    }
    let mut cs: Vec<Vec<usize>> = by.into_values().collect();
    cs.sort_by_key(|c| c[0]);
    cs.iter().map(|c| ix.vertices_of(c)).collect()
}

/// Asynchronous label propagation (Raghavan et al.): every vertex repeatedly adopts the most
/// frequent label among its neighbours (edge weights count), ties broken at random.
pub fn label_propagation<G: Graph>(
    g: &G,
    max_iterations: usize,
    rng: &mut impl Rng,
) -> Vec<Vec<G::Vertex>> {
    let ix = Indexed::new(g);
    let n = ix.n();
    let mut label: Vec<usize> = (0..n).collect();
    let mut order: Vec<usize> = (0..n).collect();
    for _ in 0..max_iterations {
        order.shuffle(rng);
        let mut changed = false;
        for &v in &order {
            let mut score: HashMap<usize, f64> = HashMap::new();
            for &(u, k) in ix.out[v]
                .iter()
                .chain(if ix.directed { &ix.inn[v][..] } else { &[] })
            {
                if u != v {
                    *score.entry(label[u]).or_default() += ix.w[k];
                }
            }
            let Some(best) = score.values().copied().max_by(|a, b| a.total_cmp(b)) else {
                continue;
            };
            let ties: Vec<usize> = score
                .iter()
                .filter(|(_, s)| **s == best)
                .map(|(l, _)| *l)
                .collect();
            if !ties.contains(&label[v]) {
                label[v] = ties[rng.random_range(0..ties.len())];
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    groups(&ix, &label)
}

/// k-spanning-tree clustering: build a minimum spanning forest and cut its heaviest edges
/// until `k` clusters remain.
///
/// # Errors
///
/// Returns [`GraphError::InvalidParameter`] if a parameter is out of range. Errors of the graph
/// operations it performs are propagated.
pub fn k_spanning_tree_clustering<G: Graph>(g: &G, k: usize) -> Result<Vec<Vec<G::Vertex>>> {
    let ix = Indexed::new(g);
    if k == 0 || k > ix.n() {
        return Err(GraphError::InvalidParameter {
            name: "k",
            requirement: if k == 0 {
                crate::ParameterRequirement::Positive
            } else {
                crate::ParameterRequirement::AtMostVertexCount
            },
        });
    }
    let tree = kruskal(g);
    let mut edges: Vec<usize> = tree
        .edges
        .iter()
        .map(|e| ix.es.iter().position(|x| x == e).unwrap())
        .collect();
    edges.sort_by(|&a, &b| ix.w[a].total_cmp(&ix.w[b]));
    let mut uf = UnionFind::new(ix.n());
    for &e in &edges {
        uf.union(ix.ends[e].0, ix.ends[e].1);
    }
    // the forest may already have more than one component; cut heaviest edges until k remain
    let mut keep = edges.len();
    while uf.set_count() < k && keep > 0 {
        keep -= 1;
        uf = UnionFind::new(ix.n());
        for &e in &edges[..keep] {
            uf.union(ix.ends[e].0, ix.ends[e].1);
        }
    }
    if uf.set_count() > k {
        return Err(GraphError::InvalidParameter {
            name: "k",
            requirement: crate::ParameterRequirement::Consistent,
        });
    }
    let label: Vec<usize> = (0..ix.n()).map(|v| uf.find(v)).collect();
    Ok(groups(&ix, &label))
}

// ---------------------------------------------------------------------------------------------
// JGraphT's clustering classes

use super::interfaces::{Clustering, ClusteringAlgorithm};
use super::scoring::{EdgeBetweennessCentrality, OverflowStrategy};
use crate::graph::{GraphExt, UndirectedGraph};
use crate::util::OrderedF64;
use crate::util::java::{
    RandomSource, java_hash_order, java_hash_set_order, java_shuffle, java_string_hash,
};
use crate::view::MaskSubgraph;
use indexmap::{IndexMap, IndexSet};
use rheaps::AddressableHeap;
use rheaps::tree::PairingHeap;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// A [modularity](https://en.wikipedia.org/wiki/Modularity_(networks)) measurer.
///
/// This is a utility class which computes the modularity function. It takes as input a list of
/// vertex classes $C$ and a graph $G$ and calculates: $Q = \frac{1}{2m} \sum_{ij} \left( A_{ij} -
/// \frac{k_i k_j}{2m} \right) \delta(C_i, C_j)$. Here $m$ is the total number of edges and $k_i$ is
/// the degree of vertex $i$. $A_{ij}$ is either $1$ or $0$ depending on whether edge $(i,j)$ belongs
/// to the graph and $\delta(C_i, C_j)$ is 1 if vertices $i$ and $j$ belong to the same class, $0$
/// otherwise.
///
/// # Rust notes
///
/// Modularity of a partition of an undirected (possibly weighted) graph
/// (`UndirectedModularityMeasurer`).
pub struct UndirectedModularityMeasurer<'g, G: Graph> {
    graph: &'g G,
    m: f64,
    degrees: HashMap<G::Vertex, f64>,
}

impl<'g, G: UndirectedGraph + IncidenceGraph> UndirectedModularityMeasurer<'g, G> {
    /// Construct a new measurer
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::EdgeNotFound`] if an edge argument is not in the graph. Errors of the
    /// graph operations it performs are propagated.
    ///
    /// # Panics
    ///
    /// Panics only if the graph breaks the integrity contract of [`Graph`] (an edge without endpoints or weight), or if an internal invariant is violated, which indicates a bug in this library.
    pub fn new(graph: &'g G) -> Result<Self> {
        let mut degrees = HashMap::new();
        let m;
        if graph.graph_type().weighted {
            m = graph
                .edges()
                .map(|e| {
                    let e = e.borrow();
                    graph.weight_of(e)
                })
                .sum();
            for v in graph.vertices() {
                let v = v.borrow();
                let mut sum = 0.0;
                for e in graph.out_edges_of(v) {
                    let u = graph
                        .opposite_vertex(e, v)
                        .ok_or(crate::GraphError::EdgeNotFound)?;
                    let w = graph.weight_of(e);
                    sum += if u == v { 2.0 * w } else { w };
                }
                degrees.insert(v.clone(), sum);
            }
        } else {
            m = graph.edge_count() as f64;
            for v in graph.vertices() {
                let v = v.borrow();
                degrees.insert(v.clone(), graph.degree_of(v) as f64);
            }
        }
        Ok(UndirectedModularityMeasurer { graph, m, degrees })
    }

    /// The modularity of `partitions`, which must cover every vertex.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::MissingVertexData`] if a map or function does not cover every vertex;
    /// [`GraphError::EdgeNotFound`] if an edge argument is not in the graph. Errors of the graph
    /// operations it performs are propagated.
    ///
    /// # Panics
    ///
    /// Panics only if the graph breaks the integrity contract of [`Graph`] (an edge without endpoints or weight), or if an internal invariant is violated, which indicates a bug in this library.
    pub fn modularity(&self, partitions: &[HashSet<G::Vertex>]) -> Result<f64> {
        let total = partitions.len();
        let mut vertex_partition: HashMap<&G::Vertex, usize> = HashMap::new();
        let mut weighted_degree = vec![0.0; total];
        for (p, partition) in partitions.iter().enumerate() {
            for v in partition {
                vertex_partition.insert(v, p);
                let d = self
                    .degrees
                    .get(v)
                    .ok_or(GraphError::MissingVertexData("partition"))?;
                weighted_degree[p] += d;
            }
        }
        let mut edge_weight = vec![0.0; total];
        for e in self.graph.edges() {
            let e = e.borrow();
            let (v, u) = (
                self.graph
                    .edge_source(e)
                    .ok_or(crate::GraphError::EdgeNotFound)?,
                self.graph
                    .edge_target(e)
                    .ok_or(crate::GraphError::EdgeNotFound)?,
            );
            let pv = vertex_partition
                .get(v)
                .ok_or(GraphError::MissingVertexData("partition"))?;
            let pu = vertex_partition
                .get(u)
                .ok_or(GraphError::MissingVertexData("partition"))?;
            if pv == pu {
                edge_weight[*pv] += self.graph.weight_of(e);
            }
        }
        let mut modularity = 0.0;
        for p in 0..total {
            let expected = weighted_degree[p] * weighted_degree[p] / (2.0 * self.m);
            modularity += 2.0 * edge_weight[p] - expected;
        }
        Ok(modularity / (2.0 * self.m))
    }
}

/// The Girvan-Newman clustering algorithm.
///
/// The algorithm is described in: Girvan, Michelle, and Mark EJ Newman. "Community structure in
/// social and biological networks." Proceedings of the national academy of sciences 99.12 (2002):
/// 7821-7826.
///
/// Running time is $O(m^2 n)$ or $O(m^2n + m n^2 \log n)$ for weighted graphs.
///
/// # Rust notes
///
/// Girvan–Newman divisive clustering: removes the edge of highest betweenness until the graph
/// has `k` connected components (`GirvanNewmanClustering`).
pub struct GirvanNewmanClustering<'g, G: Graph> {
    graph: &'g G,
    k: usize,
    overflow: OverflowStrategy,
    start_vertices: Option<Vec<G::Vertex>>,
}

impl<'g, G: Graph> GirvanNewmanClustering<'g, G> {
    /// Create a new clustering algorithm.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn new(graph: &'g G, k: usize) -> Result<Self> {
        Self::with_options(graph, k, OverflowStrategy::ThrowExceptionOnOverflow, None)
    }

    /// Creates an instance with the given options.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if a parameter is out of range. Errors of the graph
    /// operations it performs are propagated.
    pub fn with_options(
        graph: &'g G,
        k: usize,
        overflow: OverflowStrategy,
        start_vertices: Option<Vec<G::Vertex>>,
    ) -> Result<Self> {
        if k < 1 || k > graph.vertex_count() {
            return Err(GraphError::InvalidParameter {
                name: "k",
                requirement: if k == 0 {
                    crate::ParameterRequirement::Positive
                } else {
                    crate::ParameterRequirement::AtMostVertexCount
                },
            });
        }
        Ok(GirvanNewmanClustering {
            graph,
            k,
            overflow,
            start_vertices,
        })
    }
}

impl<G: OutgoingGraph> ClusteringAlgorithm<G::Vertex> for GirvanNewmanClustering<'_, G> {
    /// Computes a clustering.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        let g = self.graph;
        let mut removed: HashSet<G::Edge> = HashSet::new();
        loop {
            let view =
                MaskSubgraph::new(g, |_: &G::Vertex| false, |e: &G::Edge| removed.contains(e));
            let ccs = super::connectivity::connected_components(&view);
            if ccs.len() == self.k {
                return Ok(Clustering::new(
                    ccs.into_iter().map(|c| c.into_iter().collect()).collect(),
                ));
            }
            let mut bc = EdgeBetweennessCentrality::with_options(
                &view,
                self.overflow,
                self.start_vertices.clone(),
            )?;
            let mut max_edge: Option<G::Edge> = None;
            let mut max_centrality = 0.0f64;
            for (e, &score) in bc.scores()? {
                if score.total_cmp(&max_centrality).is_gt() || max_edge.is_none() {
                    max_edge = Some(e.clone());
                    max_centrality = score;
                }
            }
            let Some(edge) = max_edge else {
                return Err(GraphError::InvalidGraph(crate::GraphProperty::HasEdges));
            };
            drop(bc);
            removed.insert(edge);
        }
    }
}

/// The k spanning tree clustering algorithm.
///
/// The algorithm finds a minimum spanning tree $T$ using Prim's algorithm, then executes Kruskal's
/// algorithm only on the edges of $T$ until $k$ trees are formed. The resulting trees are the final
/// clusters. The total running time is $O(m + n \log n)$.
///
/// The algorithm is strongly related to single linkage cluster analysis, also known as single-link
/// clustering. For more information see: J. C. Gower and G. J. S. Ross. Minimum Spanning Trees and
/// Single Linkage Cluster Analysis. Journal of the Royal Statistical Society. Series C (Applied
/// Statistics), 18(1):54--64, 1969.
///
/// # Rust notes
///
/// Clustering by cutting the heaviest edges of a minimum spanning tree (`KSpanningTreeClustering`).
pub struct KSpanningTreeClustering<'g, G: Graph> {
    graph: &'g G,
    k: usize,
}

impl<'g, G: UndirectedGraph> KSpanningTreeClustering<'g, G> {
    /// Create a new clustering algorithm.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if a parameter is out of range. Errors of the graph
    /// operations it performs are propagated.
    pub fn new(graph: &'g G, k: usize) -> Result<Self> {
        if k < 1 || k > graph.vertex_count() {
            return Err(GraphError::InvalidParameter {
                name: "k",
                requirement: if k == 0 {
                    crate::ParameterRequirement::Positive
                } else {
                    crate::ParameterRequirement::AtMostVertexCount
                },
            });
        }
        Ok(KSpanningTreeClustering { graph, k })
    }
}

impl<G: Graph> ClusteringAlgorithm<G::Vertex> for KSpanningTreeClustering<'_, G> {
    /// Computes a clustering.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        let g = self.graph;
        let mut edges = super::spanning::prim(g).edges;
        edges.sort_by(|a, b| g.weight_of(a).total_cmp(&g.weight_of(b)));
        let mut forest = super::util::UnionFind::new(g.vertices_cloned());
        for edge in edges {
            if forest.number_of_sets() == self.k {
                break;
            }
            let (s, t) = (
                g.edge_source(&edge)
                    .ok_or(crate::GraphError::EdgeNotFound)?,
                g.edge_target(&edge)
                    .ok_or(crate::GraphError::EdgeNotFound)?,
            );
            if forest.find(s)? == forest.find(t)? {
                continue;
            }
            forest.union(s, t)?;
        }
        let mut cluster_map: IndexMap<G::Vertex, IndexSet<G::Vertex>> = IndexMap::new();
        for v in g.vertices() {
            let v = v.borrow();
            let rv = forest.find(v)?;
            cluster_map.entry(rv).or_default().insert(v.clone());
        }
        Ok(Clustering::new(cluster_map.into_values().collect()))
    }
}

/// A naive implementation of greedy modularity maximization for community detection.
///
/// The algorithm partitions the vertices of an undirected graph into communities by greedily
/// maximizing the [modularity](https://en.wikipedia.org/wiki/Modularity_(networks)) of
/// possible communities. Greedy modularity maximization begins with each node in its own community
/// and repeatedly joins the pair of communities that lead to the largest modularity until no further
/// increase in modularity is possible (a maximum).
///
/// This implementation is simple but computationally expensive, with a worst-case complexity of
/// **O(n^4)**. It is intended as an easy-to-understand reference implementation rather than a
/// performance-optimized solution.
///
/// # Rust notes
///
/// Greedy agglomerative modularity maximisation by exhaustive pair merging, `O(n^3)` merges to
/// try (`NaiveGreedyModularityAlgorithm`); mostly useful as a reference.
pub struct NaiveGreedyModularityAlgorithm<'g, G: Graph> {
    graph: &'g G,
}

impl<'g, G: UndirectedGraph> NaiveGreedyModularityAlgorithm<'g, G> {
    /// Create a new Naive Greedy clustering algorithm.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn new(graph: &'g G) -> Result<Self> {
        Ok(NaiveGreedyModularityAlgorithm { graph })
    }
}

impl<G: UndirectedGraph + IncidenceGraph> ClusteringAlgorithm<G::Vertex>
    for NaiveGreedyModularityAlgorithm<'_, G>
{
    /// Computes a clustering.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        let mut communities: Vec<HashSet<G::Vertex>> = self
            .graph
            .vertices()
            .map(|v| {
                let v = v.borrow();
                HashSet::from([v.clone()])
            })
            .collect();
        let measurer = UndirectedModularityMeasurer::new(self.graph)?;
        let mut old: Option<f64> = None;
        let mut cur = measurer.modularity(&communities)?;
        while old.is_none_or(|o| o < cur) {
            old = Some(cur);
            let mut best: Option<Vec<HashSet<G::Vertex>>> = None;
            for i in 0..communities.len() {
                for j in 0..communities.len() {
                    if j <= i {
                        continue;
                    }
                    let mut trial: Vec<HashSet<G::Vertex>> = (0..communities.len())
                        .filter(|&k| k != i && k != j)
                        .map(|k| communities[k].clone())
                        .collect();
                    let merge: HashSet<G::Vertex> =
                        communities[i].union(&communities[j]).cloned().collect();
                    trial.push(merge);
                    let modularity = measurer.modularity(&trial)?;
                    if modularity >= cur {
                        cur = modularity;
                        best = Some(trial);
                    }
                }
            }
            match best {
                None => break,
                Some(b) => communities = b,
            }
        }
        Ok(Clustering::new(
            communities
                .into_iter()
                .map(|c| c.into_iter().collect())
                .collect(),
        ))
    }
}

type MaxHeap = PairingHeap<Reverse<OrderedF64>, (usize, usize)>;
type Handle = <MaxHeap as AddressableHeap<Reverse<OrderedF64>, (usize, usize)>>::Handle;

/// The Greedy Modularity algorithm.
///
/// The algorithm partitions the vertices of an undirected graph into communities by greedily
/// maximizing the [modularity](https://en.wikipedia.org/wiki/Modularity_(networks)) of
/// possible communities. Greedy modularity maximization begins with each node in its own community
/// and repeatedly joins the pair of communities that lead to the largest modularity until no further
/// increase in modularity is possible (a maximum).
///
/// The algorithm is due to Clauset, Newman and Moore. It is described in detail in the following
/// [paper](https://doi.org/10.1103/PhysRevE.70.066111):
///
/// - Clauset, A., Newman, M. E., & Moore, C. “Finding community structure in very large
///   networks.” Physical Review E 70(6), 2004.
///
/// # Rust notes
///
/// Clauset–Newman–Moore greedy modularity maximisation with heaps (`GreedyModularityAlgorithm`),
/// for directed and undirected graphs.
///
/// Communities are processed in graph vertex order wherever JGraphT iterates Java hash or tree
/// sets of (integer) vertices, and the result lists them by the position of their representative.
pub struct GreedyModularityAlgorithm<'g, G: Graph> {
    graph: &'g G,
    java_hash: Option<Box<dyn Fn(&G::Vertex) -> i32 + 'g>>,
}

impl<'g, G: Graph> GreedyModularityAlgorithm<'g, G> {
    /// Create a new clustering algorithm.
    pub fn new(graph: &'g G) -> Self {
        GreedyModularityAlgorithm {
            graph,
            java_hash: None,
        }
    }

    /// Visits the neighbours of a merge in the order JGraphT's `HashSet` does, given the vertices'
    /// Java `hashCode` (for `Integer` vertices: the value). Without it neighbours are visited in
    /// graph order, which differs from Java once vertex values exceed the hash table size; ties
    /// between equal modularity gains are then resolved differently.
    pub fn with_java_hash(mut self, hash: impl Fn(&G::Vertex) -> i32 + 'g) -> Self {
        self.java_hash = Some(Box::new(hash));
        self
    }
}

impl<G: IncidenceGraph> ClusteringAlgorithm<G::Vertex> for GreedyModularityAlgorithm<'_, G> {
    /// Computes a clustering.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        let g = self.graph;
        let vs: Vec<G::Vertex> = g.vertices_cloned().collect();
        let index: HashMap<&G::Vertex, usize> =
            vs.iter().enumerate().map(|(i, v)| (v, i)).collect();
        let mut communities: BTreeMap<usize, Vec<usize>> =
            (0..vs.len()).map(|i| (i, vec![i])).collect();
        let m = g.edge_count() as f64;

        // dQ[i][j]: change of modularity when merging communities i and j
        let mut dq: BTreeMap<usize, BTreeMap<usize, f64>> = BTreeMap::new();
        for e in g.edges() {
            let e = e.borrow();
            let (vi, vj) = (
                index[g.edge_source(e).ok_or(crate::GraphError::EdgeNotFound)?],
                index[g.edge_target(e).ok_or(crate::GraphError::EdgeNotFound)?],
            );
            if vi == vj {
                continue;
            }
            let ki = g.degree_of(&vs[vi]) as i64;
            let kj = g.degree_of(&vs[vj]) as i64;
            let value = (1.0 / m) - ((ki * kj) as f64 / (2.0 * m * m));
            dq.entry(vi).or_default().insert(vj, value);
            dq.entry(vj).or_default().insert(vi, value);
        }

        let mut dq_heap: HashMap<usize, MaxHeap> = HashMap::new();
        let mut dq_handles: HashMap<usize, HashMap<usize, Handle>> = HashMap::new();
        let mut max_heap: MaxHeap = PairingHeap::new();
        let mut max_handles: HashMap<usize, Handle> = HashMap::new();
        for (&vi, columns) in &dq {
            let mut heap: MaxHeap = PairingHeap::new();
            let mut handles = HashMap::new();
            for (&vj, &value) in columns {
                handles.insert(vj, heap.insert(Reverse(OrderedF64(value)), (vi, vj)));
            }
            let (_, key, val) = heap.peek().unwrap();
            let (key, val) = (*key, *val);
            max_handles.insert(vi, max_heap.insert(key, val));
            dq_heap.insert(vi, heap);
            dq_handles.insert(vi, handles);
        }

        let mut a: Vec<f64> = vec![0.0; vs.len()];
        let mut b: Vec<f64>;
        if g.graph_type().directed {
            b = vec![0.0; vs.len()];
            for i in 0..vs.len() {
                a[i] = g.out_degree_of(&vs[i]) as f64 / m;
                b[i] = g.in_degree_of(&vs[i]) as f64 / m;
            }
        } else {
            for i in 0..vs.len() {
                a[i] = g.degree_of(&vs[i]) as f64 / (2.0 * m);
            }
            b = a.clone();
        }

        while dq.len() != 1 {
            let Some((_, max_key, max_val)) = max_heap.peek() else {
                break;
            };
            if max_key.0.0 <= 0.0 {
                break;
            }
            let (i, j) = *max_val;
            let nbrs_i: BTreeSet<usize> = dq[&i].keys().copied().collect();
            let nbrs_j: BTreeSet<usize> = dq[&j].keys().copied().collect();
            let both: BTreeSet<usize> = nbrs_i.intersection(&nbrs_j).copied().collect();
            let all_nbrs: Vec<usize> = {
                let first: Vec<usize> = nbrs_i.iter().copied().collect();
                let rest: Vec<usize> = nbrs_j
                    .iter()
                    .copied()
                    .filter(|x| !nbrs_i.contains(x))
                    .collect();
                let ordered = match &self.java_hash {
                    Some(hash) => java_hash_set_order(first, rest, |&x| hash(&vs[x])),
                    None => {
                        let mut all: Vec<usize> = first.into_iter().chain(rest).collect();
                        all.sort_unstable();
                        all
                    }
                };
                ordered.into_iter().filter(|&x| x != i && x != j).collect()
            };
            for &k in &all_nbrs {
                let new_dq_jk = if both.contains(&k) {
                    dq[&i][&k] + dq[&j][&k]
                } else if nbrs_i.contains(&k) {
                    dq[&i][&k] - (a[j] * b[k] + a[k] * b[j])
                } else {
                    dq[&j][&k] - (a[i] * b[k] + a[k] * b[i])
                };
                dq.get_mut(&j).unwrap().insert(k, new_dq_jk);
                dq.get_mut(&k).unwrap().insert(j, new_dq_jk);
                let new_key = Reverse(OrderedF64(new_dq_jk));
                let j_handle = dq_handles[&k].get(&j).copied();
                match j_handle {
                    None => {
                        let heap = dq_heap.get_mut(&k).unwrap();
                        let new_handle = heap.insert(new_key, (k, j));
                        dq_handles.get_mut(&k).unwrap().insert(j, new_handle);
                        if heap.peek().map(|(h, _, _)| h) == Some(new_handle) {
                            max_heap.delete(max_handles[&k]).ok();
                            max_handles.insert(k, max_heap.insert(new_key, (k, j)));
                        }
                    }
                    Some(jh) => {
                        let heap = dq_heap.get_mut(&k).unwrap();
                        let is_j_max = heap.peek().map(|(h, _, _)| h) == Some(jh);
                        heap.delete(jh).ok();
                        let new_handle = heap.insert(new_key, (k, j));
                        dq_handles.get_mut(&k).unwrap().insert(j, new_handle);
                        if heap.peek().map(|(h, _, _)| h) == Some(new_handle) {
                            max_heap.delete(max_handles[&k]).ok();
                            max_handles.insert(k, max_heap.insert(new_key, (k, j)));
                        } else if is_j_max {
                            max_heap.delete(max_handles[&k]).ok();
                            let (_, key, val) = heap.peek().unwrap();
                            let (key, val) = (*key, *val);
                            max_handles.insert(k, max_heap.insert(key, val));
                        }
                    }
                }
                if let Some(ih) = dq_handles[&k].get(&i).copied() {
                    let previous_max_k = max_handles[&k];
                    let heap = dq_heap.get_mut(&k).unwrap();
                    let i_value = *heap.value(ih).unwrap();
                    let is_i_max = *max_heap.value(previous_max_k).unwrap() == i_value;
                    heap.delete(ih).ok();
                    dq_handles.get_mut(&k).unwrap().remove(&i);
                    if is_i_max {
                        max_heap.delete(previous_max_k).ok();
                        let (_, key, val) = heap.peek().unwrap();
                        let (key, val) = (*key, *val);
                        max_handles.insert(k, max_heap.insert(key, val));
                    }
                }
            }
            for columns in dq.values_mut() {
                columns.remove(&i);
            }
            dq.remove(&i);
            dq_heap.remove(&i);
            dq_handles.remove(&i);
            if let Some(h) = max_handles.remove(&i) {
                max_heap.delete(h).ok();
            }
            let mut new_j_heap: MaxHeap = PairingHeap::new();
            let mut new_j_handles = HashMap::new();
            for (&col, &value) in &dq[&j] {
                new_j_handles.insert(col, new_j_heap.insert(Reverse(OrderedF64(value)), (j, col)));
            }
            let first = new_j_heap.peek().map(|(_, key, val)| (*key, *val));
            dq_heap.insert(j, new_j_heap);
            dq_handles.insert(j, new_j_handles);
            if let Some(h) = max_handles.remove(&j) {
                max_heap.delete(h).ok();
            }
            if let Some((key, val)) = first {
                max_handles.insert(j, max_heap.insert(key, val));
            }
            let moved = communities.remove(&i).unwrap();
            communities.get_mut(&j).unwrap().extend(moved);
            a[j] += a[i];
            a[i] = 0.0;
            if g.graph_type().directed {
                b[j] += b[i];
                b[i] = 0.0;
            } else {
                // undirected: JGraphT uses one map for both `a` and `b`
                b[j] = a[j];
                b[i] = a[i];
            }
        }
        Ok(Clustering::new(
            communities
                .into_values()
                .map(|c| c.into_iter().map(|i| vs[i].clone()).collect())
                .collect(),
        ))
    }
}

/// A label propagation clustering algorithm.
///
/// The algorithm is a near linear time algorithm capable of discovering communities in large graphs.
/// It is described in detail in the following
/// [paper](http://dx.doi.org/10.1103/PhysRevE.76.036106):
///
/// - Raghavan, U. N., Albert, R., and Kumara, S. (2007). Near linear time algorithm to detect
///   community structures in large-scale networks. Physical review E, 76(3), 036106.
///
/// As the paper title suggests the running time is close to linear. The algorithm runs in
/// iterations, each of which runs in $O(n + m)$ where $n$ is the number of vertices and $m$ is the
/// number of edges. The authors found experimentally that in most cases, 95% of the nodes or more
/// are classified correctly by the end of iteration 5. See the paper for more details.
///
/// The algorithm is randomized, meaning that two runs on the same graph may return different
/// results. If the user requires deterministic behavior, the random number generator can be provided
/// by the constructor.
///
/// # Rust notes
///
/// Asynchronous label propagation clustering as in JGraphT (`LabelPropagationClustering`): vertices
/// in random order adopt the most frequent neighbour label, ties broken at random.
pub struct LabelPropagationClustering<'g, G: Graph, R> {
    graph: &'g G,
    max_iterations: usize,
    rng: std::cell::RefCell<R>,
}

impl<'g, G: UndirectedGraph, R: RandomSource> LabelPropagationClustering<'g, G, R> {
    /// `max_iterations == 0` means no limit.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn new(graph: &'g G, max_iterations: usize, rng: R) -> Result<Self> {
        Ok(LabelPropagationClustering {
            graph,
            max_iterations,
            rng: std::cell::RefCell::new(rng),
        })
    }
}

impl<G: IncidenceGraph, R: RandomSource> ClusteringAlgorithm<G::Vertex>
    for LabelPropagationClustering<'_, G, R>
{
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        let g = self.graph;
        let mut rng = self.rng.borrow_mut();
        let vs: Vec<G::Vertex> = g.vertices_cloned().collect();
        let index: HashMap<&G::Vertex, usize> =
            vs.iter().enumerate().map(|(i, v)| (v, i)).collect();
        let nbrs: Vec<Vec<usize>> = vs
            .iter()
            .map(|v| {
                g.edges_of(v)
                    .map(|e| index[g.opposite_vertex(e, v).unwrap()])
                    .collect()
            })
            .collect();
        let mut labels: Vec<usize> = (0..vs.len()).collect();

        // (label -> count) in insertion order, plus the largest count among *other* labels
        let counts_and_max = |v: usize, labels: &[usize]| -> (Vec<(usize, usize)>, usize) {
            let mut counts: Vec<(usize, usize)> = Vec::new();
            let v_label = labels[v];
            let mut max_count = 0;
            for &u in &nbrs[v] {
                let u_label = labels[u];
                let new_count = match counts.iter_mut().find(|(l, _)| *l == u_label) {
                    Some((_, c)) => {
                        *c += 1;
                        *c
                    }
                    None => {
                        counts.push((u_label, 1));
                        1
                    }
                };
                if new_count > max_count && u_label != v_label {
                    max_count = new_count;
                }
            }
            (counts, max_count)
        };
        let should_stop = |labels: &[usize]| -> bool {
            (0..vs.len()).all(|v| {
                let (counts, max_count) = counts_and_max(v, labels);
                let v_count = counts
                    .iter()
                    .find(|(l, _)| *l == labels[v])
                    .map_or(0, |c| c.1);
                max_count <= v_count
            })
        };

        let mut iteration = 0;
        loop {
            if self.max_iterations > 0 && iteration > self.max_iterations {
                break;
            }
            let mut any_change = false;
            let mut all: Vec<usize> = (0..vs.len()).collect();
            java_shuffle(&mut all, &mut *rng);
            for &v in &all {
                if g.degree_of(&vs[v]) == 0 {
                    continue;
                }
                let (counts, other_max) = counts_and_max(v, &labels);
                let old = labels[v];
                let v_count = counts.iter().find(|(l, _)| *l == old).map_or(0, |c| c.1);
                let max_count = other_max.max(v_count);
                // Java iterates a HashMap<String, Integer> keyed by the label's decimal string
                let candidates: Vec<usize> = counts
                    .iter()
                    .filter(|(_, c)| *c == max_count)
                    .map(|(l, _)| *l)
                    .collect();
                let ordered_all = java_hash_order(counts.iter().map(|(l, _)| *l).collect(), |l| {
                    java_string_hash(&l.to_string())
                });
                let max_labels: Vec<usize> = ordered_all
                    .into_iter()
                    .filter(|l| candidates.contains(l))
                    .collect();
                let new_label = max_labels[rng.next_int_bound(max_labels.len())];
                if new_label != old {
                    labels[v] = new_label;
                    any_change = true;
                }
            }
            if !any_change || should_stop(&labels) {
                break;
            }
            iteration += 1;
        }

        // connected groups of equal labels, numbered in vertex order
        let mut final_labels: Vec<Option<usize>> = vec![None; vs.len()];
        let mut next_label = 0;
        for v in 0..vs.len() {
            if final_labels[v].is_some() {
                continue;
            }
            let current = next_label;
            next_label += 1;
            final_labels[v] = Some(current);
            let mut frontier = std::collections::VecDeque::from([v]);
            while let Some(u) = frontier.pop_front() {
                for &w in &nbrs[u] {
                    if labels[w] != labels[u] || final_labels[w].is_some() {
                        continue;
                    }
                    final_labels[w] = Some(current);
                    frontier.push_back(w);
                }
            }
        }
        let mut cluster_map: IndexMap<usize, IndexSet<G::Vertex>> = IndexMap::new();
        for v in 0..vs.len() {
            cluster_map
                .entry(final_labels[v].unwrap())
                .or_default()
                .insert(vs[v].clone());
        }
        Ok(Clustering::new(cluster_map.into_values().collect()))
    }
}

/// Implementation of the Overlapping Clustering Algorithm.
///
/// The algorithm is described in the paper: Bradley S. Rees & Keith B. Gallagher (2010),
/// Overlapping Community Detection by Collective Friendship Group Inference.
///
/// The algorithm is split into three distinct parts: finding friendship groups, removing proper
/// subsets, and finally merging close sets.
///
/// Friendship groups are found by generating the egonet of each vertex (see
/// [`EgonetGraphGenerator`](crate::generate::EgonetGraphGenerator)) without the ego vertex: each
/// connected component of that egonet, together with the ego, is a friendship group. Groups that
/// are a proper subset of another group are removed. Two sets are considered close when, with
/// $|B| \geq |A|$, the condition $|A| - |A \cap B| \leq 1$ holds; close sets are merged until no
/// two sets are close.
///
/// The clusters may overlap, and a vertex without neighbours belongs to no cluster. In a directed
/// graph the egonet follows edge directions and its components are weakly connected.
///
/// Finding the groups runs one bounded breadth-first search per vertex; removing subsets and
/// merging compare groups pairwise, so the running time is quadratic in the number of groups.
///
/// # Rust notes
///
/// The merging step is greedy: each set absorbs the first set close to it, and closeness is not
/// transitive and changes as sets grow, so the clusters depend on the order in which the groups
/// are visited. JGraphT finds the friendship groups on a thread pool and visits them in the
/// iteration order of a `HashSet`, which follows the vertices' hash codes. This port runs
/// sequentially and visits the groups in the order they are found (vertices in graph order, the
/// components of each egonet in the order of their first vertex), so its clusters are
/// deterministic and independent of hashing, but they can differ from JGraphT's on the same
/// graph. Either way no two final clusters are close. The
/// intermediate results are available through [`friendship_groups`](Self::friendship_groups) and
/// [`maximal_friendship_groups`](Self::maximal_friendship_groups).
///
/// ```
/// use jgrapht::alg::clustering::OverlappingClustering;
/// use jgrapht::alg::interfaces::ClusteringAlgorithm;
/// use jgrapht::*;
///
/// // Two triangles sharing vertex 2.
/// let mut g = UGraph::<u32>::simple();
/// for (u, v) in [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 2)] {
///     g.add_edge_with_vertices(u, v)?;
/// }
/// let clustering = OverlappingClustering::new(&g).clustering()?;
/// assert_eq!(clustering.number_clusters(), 2);
/// // vertex 2 is in both clusters
/// assert!(clustering.clusters().iter().all(|cluster| cluster.contains(&2)));
/// # Ok::<(), GraphError>(())
/// ```
pub struct OverlappingClustering<'g, G: Graph> {
    graph: &'g G,
    radius: usize,
}

impl<'g, G: OutgoingGraph> OverlappingClustering<'g, G> {
    /// Default radius of the egonets: the neighbours of each vertex.
    pub const DEFAULT_RADIUS: usize = 1;

    /// Creates the algorithm with egonets of radius [`Self::DEFAULT_RADIUS`].
    pub fn new(graph: &'g G) -> Self {
        OverlappingClustering {
            graph,
            radius: Self::DEFAULT_RADIUS,
        }
    }

    /// Uses egonets of the given radius (the limit on path length from each vertex). A radius of
    /// zero finds no groups.
    pub fn radius(mut self, radius: usize) -> Self {
        self.radius = radius;
        self
    }

    /// The distinct friendship groups: for every vertex, each connected component of its egonet
    /// without the vertex itself, with the vertex added. They are listed in the order they are
    /// found: by vertex in graph order, then by the first vertex of each component in distance
    /// order from the vertex.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidGraph`] if the graph has both directed and undirected edges.
    pub fn friendship_groups(&self) -> Result<Vec<IndexSet<G::Vertex>>> {
        let mut groups = SetList::default();
        for ego in self.graph.vertices_cloned() {
            let egonet = crate::generate::EgonetGraphGenerator::new(self.graph, ego.clone())?
                .radius(self.radius)
                .include_ego(false);
            let vertices = egonet.vertices();
            let index: HashMap<&G::Vertex, usize> =
                vertices.iter().enumerate().map(|(i, v)| (v, i)).collect();
            let mut components = UnionFind::new(vertices.len());
            for (u, v, _) in egonet.edges(&vertices) {
                components.union(index[&u], index[&v]);
            }
            let mut by_root: IndexMap<usize, IndexSet<G::Vertex>> = IndexMap::new();
            for (i, v) in vertices.iter().enumerate() {
                by_root
                    .entry(components.find(i))
                    .or_default()
                    .insert(v.clone());
            }
            for mut group in by_root.into_values() {
                group.insert(ego.clone());
                groups.insert(group);
            }
        }
        Ok(groups.sets)
    }

    /// The friendship groups that are not a proper subset of another friendship group.
    ///
    /// # Errors
    ///
    /// The errors of [`friendship_groups`](Self::friendship_groups).
    pub fn maximal_friendship_groups(&self) -> Result<Vec<IndexSet<G::Vertex>>> {
        Ok(remove_proper_subsets(self.friendship_groups()?))
    }
}

impl<G: OutgoingGraph> ClusteringAlgorithm<G::Vertex> for OverlappingClustering<'_, G> {
    /// Merges the maximal friendship groups until no two of them are close.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidGraph`] if the graph has both directed and undirected edges.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        Ok(Clustering::new(merge_close_sets(
            self.maximal_friendship_groups()?,
        )))
    }
}

/// Distinct vertex sets in insertion order; equal sets (in any element order) are stored once.
struct SetList<V> {
    sets: Vec<IndexSet<V>>,
    by_hash: HashMap<u64, Vec<usize>>,
}

impl<V> Default for SetList<V> {
    fn default() -> Self {
        SetList {
            sets: Vec::new(),
            by_hash: HashMap::new(),
        }
    }
}

impl<V: Eq + std::hash::Hash> SetList<V> {
    fn insert(&mut self, set: IndexSet<V>) {
        use std::hash::BuildHasher;
        // an order-independent hash of the elements
        let hasher = std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default();
        let key = set
            .iter()
            .fold(0u64, |acc, v| acc.wrapping_add(hasher.hash_one(v)));
        let bucket = self.by_hash.entry(key).or_default();
        if bucket.iter().all(|&i| self.sets[i] != set) {
            bucket.push(self.sets.len());
            self.sets.push(set);
        }
    }
}

/// Keeps the sets that are not a proper subset of another set. The sets are distinct, so a set
/// is a proper subset of another exactly when it is smaller and contained in it.
fn remove_proper_subsets<V: Eq + std::hash::Hash>(sets: Vec<IndexSet<V>>) -> Vec<IndexSet<V>> {
    let keep: Vec<bool> = sets
        .iter()
        .map(|a| !sets.iter().any(|b| a.len() < b.len() && a.is_subset(b)))
        .collect();
    sets.into_iter()
        .zip(keep)
        .filter_map(|(set, keep)| keep.then_some(set))
        .collect()
}

/// With `|b| >= |a|`, the sets are close when `|a| - |a ∩ b| <= 1`.
fn are_close_by<V: Eq + std::hash::Hash>(a: &IndexSet<V>, b: &IndexSet<V>) -> bool {
    let (a, b) = if a.len() > b.len() { (b, a) } else { (a, b) };
    a.len() - a.intersection(b).count() <= 1
}

/// Repeatedly merges each set with the first other set close to it, until a pass
/// merges nothing (JGraphT's `mergeCloseSets`).
fn merge_close_sets<V: Eq + std::hash::Hash + Clone>(
    mut sets: Vec<IndexSet<V>>,
) -> Vec<IndexSet<V>> {
    loop {
        let mut keep = vec![true; sets.len()];
        let mut merged = false;
        for i in 0..sets.len() {
            if !keep[i] {
                continue;
            }
            for j in 0..sets.len() {
                if i != j && keep[j] && are_close_by(&sets[i], &sets[j]) {
                    let other = std::mem::take(&mut sets[j]);
                    sets[i].extend(other);
                    keep[j] = false;
                    merged = true;
                    break;
                }
            }
        }
        sets = sets
            .into_iter()
            .zip(keep)
            .filter_map(|(set, keep)| keep.then_some(set))
            .collect();
        if !merged {
            return sets;
        }
    }
}
