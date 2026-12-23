// (C) Copyright 2025-2026, by Xiangyu Mao, Hanine Gharsalli, Rayene Abbassi and Contributors.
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

//! The Louvain and Leiden community detection algorithms and their shared multilevel engine
//! (`MultilevelCommunityClustering`).

use crate::alg::interfaces::{Clustering, ClusteringAlgorithm};
use crate::graph::{GraphExt, UndirectedGraph};
use crate::{GraphError, ParameterRequirement, Result, WeightProblem};
use indexmap::{IndexMap, IndexSet};
use rand::{Rng, RngCore};
use std::cell::RefCell;
use std::collections::HashMap;

const EPS: f64 = 1e-12;
const THETA: f64 = 0.01;
const DEFAULT_MAX_ITERATIONS: usize = 100;
/// Relative improvement below which Leiden stops iterating.
const DEFAULT_TOLERANCE: f64 = 1e-3;

/// The quality function optimised by [`LeidenClustering`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Quality {
    /// Modularity with a resolution parameter.
    Modularity,
    /// The Constant Potts Model: the resolution is a density threshold.
    Cpm,
}

/// The two variants of the multilevel scheme.
#[derive(Debug, Clone, Copy)]
struct Variant {
    quality: Quality,
    /// Refine the communities before aggregating them (Leiden) or aggregate them as they are
    /// (Louvain).
    refinement: bool,
    /// How many times the whole multilevel procedure is repeated, each time from the previous
    /// result.
    max_iterations: usize,
    /// Another iteration is kept only if it raises the quality by more than this fraction of
    /// `max(1, |quality|)`.
    tolerance: f64,
}

fn check_resolution(resolution: f64) -> Result<f64> {
    if resolution.is_nan() || resolution <= 0.0 {
        Err(GraphError::must_be_positive("resolution"))
    } else if resolution.is_infinite() {
        Err(GraphError::InvalidParameter {
            name: "resolution",
            requirement: ParameterRequirement::Finite,
        })
    } else {
        Ok(resolution)
    }
}

/// The Louvain community detection algorithm for undirected graphs, weighted or not.
///
/// The algorithm is described in: Blondel, V. D., Guillaume, J.-L., Lambiotte, R., and Lefebvre,
/// E. "Fast unfolding of communities in large networks." Journal of Statistical Mechanics: Theory
/// and Experiment 2008(10), P10008 (2008).
///
/// The algorithm repeats two phases. In the first phase every vertex starts in its own community
/// and vertices are greedily moved to the neighbouring community that gives the largest increase
/// of modularity. In the second phase the communities are collapsed into the vertices of a new,
/// smaller graph. The two phases are repeated until modularity cannot be improved further.
///
/// The modularity is $Q = \frac{1}{2m} \sum_{ij} (A_{ij} - \gamma \frac{k_i k_j}{2m})
/// \delta(c_i, c_j)$ where $\gamma$ is a resolution parameter: larger values result in smaller
/// communities. Note that the Louvain method may produce communities which are internally
/// disconnected. [`LeidenClustering`] avoids this problem.
///
/// Self-loops and parallel edges are supported, the latter being treated as a single edge whose
/// weight is the sum of the weights. Edge weights must be finite and non-negative; an edge of
/// weight zero neither attracts nor connects. Unweighted graphs count every edge as 1.
///
/// The algorithm is randomised (the order in which vertices are visited): use a seeded generator
/// for reproducible results. Every call of [`clustering`](ClusteringAlgorithm::clustering) runs
/// the algorithm again and continues the random stream, so two calls can return different
/// clusterings. Clusters are listed by their first vertex in graph order.
///
/// # Rust notes
///
/// Port of JGraphT's `LouvainClustering` (jgrapht/jgrapht#1437). The graph must be undirected
/// by type, so the run-time check of Java disappears. JGraphT caches its result; here the result
/// is a value and nothing is cached. Neighbour lists are visited in insertion order instead of
/// `HashMap` order, and results for a seed are valid but not those of `java.util.Random`.
///
/// ```
/// use jgrapht::alg::clustering::LouvainClustering;
/// use jgrapht::alg::interfaces::ClusteringAlgorithm;
/// use jgrapht::*;
/// use rand::{SeedableRng, rngs::StdRng};
///
/// // two triangles joined by an edge
/// let mut g = UGraph::<u32>::simple();
/// for (a, b) in [(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5), (2, 3)] {
///     g.add_vertex(a);
///     g.add_vertex(b);
///     g.add_edge(&a, &b).unwrap();
/// }
/// let louvain = LouvainClustering::new(&g, 1.0, StdRng::seed_from_u64(7)).unwrap();
/// assert_eq!(louvain.clustering().unwrap().number_clusters(), 2);
/// ```
pub struct LouvainClustering<'g, G: UndirectedGraph, R> {
    graph: &'g G,
    resolution: f64,
    rng: RefCell<R>,
}

impl<'g, G: UndirectedGraph, R: RngCore> LouvainClustering<'g, G, R> {
    /// Creates the algorithm. `resolution` is $\gamma$; use `1.0` for plain modularity.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if `resolution` is not positive and finite.
    pub fn new(graph: &'g G, resolution: f64, rng: R) -> Result<Self> {
        Ok(LouvainClustering {
            graph,
            resolution: check_resolution(resolution)?,
            rng: RefCell::new(rng),
        })
    }
}

impl<G: UndirectedGraph, R: RngCore> ClusteringAlgorithm<G::Vertex>
    for LouvainClustering<'_, G, R>
{
    /// Computes a partition of the vertices; an isolated vertex is a cluster of its own.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidWeight`] if an edge weight is negative, NaN or infinite.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        MultilevelCommunityClustering {
            graph: self.graph,
            resolution: self.resolution,
            variant: Variant {
                quality: Quality::Modularity,
                refinement: false,
                max_iterations: 1,
                tolerance: EPS,
            },
        }
        .run(&mut *self.rng.borrow_mut())
    }
}

/// The Leiden community detection algorithm for undirected graphs, weighted or not.
///
/// The algorithm is described in: Traag, V. A., Waltman, L., and van Eck, N. J. "From Louvain to
/// Leiden: guaranteeing well-connected communities." Scientific Reports 9, 5233 (2019).
///
/// Starting from singleton communities, each iteration repeats three phases on a hierarchy of
/// aggregate graphs:
///
/// 1. *Fast local moving of nodes*: nodes are visited from a queue and greedily moved to the
///    neighbouring community that gives the largest improvement of the quality function. Only the
///    neighbours of a moved node are revisited.
/// 2. *Refinement*: inside each community, nodes start as singletons and are randomly merged into
///    well-connected sub-communities. The probability of a merge is proportional to
///    $\exp(\Delta H / \theta)$, where $\theta = 0.01$ controls the randomness.
/// 3. *Aggregation*: the refined sub-communities become the nodes of the next aggregate graph,
///    while the non-refined communities provide its initial partition.
///
/// Iterations are repeated (at most 100), starting from the previous result, until the quality
/// no longer improves noticeably. Compared to the Louvain method the refinement is meant to keep communities
/// connected.
///
/// One iteration takes close to linear time in the number of edges. Iterations stop when one
/// improves the quality by at most a relative tolerance (default `1e-3`, see
/// [`with_tolerance`](Self::with_tolerance)), or after `max_iterations`
/// ([`with_max_iterations`](Self::with_max_iterations)). On a graph without community structure
/// the quality keeps creeping up by tiny amounts, so a tolerance of `0.0` (the behaviour of the
/// JGraphT implementation) can use all 100 iterations: 78 for a random graph of 10,000 vertices
/// and 50,000 edges, about 30 times the time of [`LouvainClustering`]. The default tolerance
/// is about six times faster there and loses at most 0.002 of modularity on graphs with
/// planted communities.
///
/// Two quality functions are supported, see [`Quality`]:
///
/// - [`Quality::Modularity`]: the modularity with resolution $\gamma$,
///   $Q = \frac{1}{2m} \sum_{ij} (A_{ij} - \gamma \frac{k_i k_j}{2m}) \delta(c_i, c_j)$.
/// - [`Quality::Cpm`]: the Constant Potts Model, $H = \frac{1}{2} \sum_{ij} (A_{ij} - \gamma
///   n_i n_j) \delta(c_i, c_j)$ where every vertex has size $n_i = 1$. Here $\gamma$ is a density
///   threshold: communities are sets whose internal density exceeds $\gamma$.
///
/// Self-loops and parallel edges are supported, the latter being treated as a single edge whose
/// weight is the sum of the weights. Edge weights must be finite and non-negative; an edge of
/// weight zero neither attracts nor connects. Unweighted graphs count every edge as 1.
///
/// The algorithm is randomised: use a seeded generator for reproducible results. Every call of
/// [`clustering`](ClusteringAlgorithm::clustering) runs the algorithm again and continues the
/// random stream. Clusters are listed by their first vertex in graph order.
///
/// # Rust notes
///
/// Port of JGraphT's `LeidenClustering` (jgrapht/jgrapht#1437), which shares the engine of
/// [`LouvainClustering`]. The graph must be undirected by type. JGraphT caches its result; here
/// nothing is cached. Neighbour lists are visited in insertion order instead of `HashMap` order,
/// and results for a seed are valid but not those of `java.util.Random`.
///
/// ```
/// use jgrapht::alg::clustering::{LeidenClustering, Quality};
/// use jgrapht::alg::interfaces::ClusteringAlgorithm;
/// use jgrapht::*;
/// use rand::{SeedableRng, rngs::StdRng};
///
/// let mut g = UGraph::<u32>::simple();
/// for (a, b) in [(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5), (2, 3)] {
///     g.add_vertex(a);
///     g.add_vertex(b);
///     g.add_edge(&a, &b).unwrap();
/// }
/// let leiden =
///     LeidenClustering::new(&g, 1.0, Quality::Modularity, StdRng::seed_from_u64(7)).unwrap();
/// assert_eq!(leiden.clustering().unwrap().number_clusters(), 2);
/// ```
pub struct LeidenClustering<'g, G: UndirectedGraph, R> {
    graph: &'g G,
    resolution: f64,
    quality: Quality,
    max_iterations: usize,
    tolerance: f64,
    rng: RefCell<R>,
}

impl<'g, G: UndirectedGraph, R: RngCore> LeidenClustering<'g, G, R> {
    /// Creates the algorithm. `resolution` is $\gamma$: for modularity `1.0` is the standard
    /// choice, for [`Quality::Cpm`] it is a density threshold.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if `resolution` is not positive and finite.
    pub fn new(graph: &'g G, resolution: f64, quality: Quality, rng: R) -> Result<Self> {
        Ok(LeidenClustering {
            graph,
            resolution: check_resolution(resolution)?,
            quality,
            max_iterations: DEFAULT_MAX_ITERATIONS,
            tolerance: DEFAULT_TOLERANCE,
            rng: RefCell::new(rng),
        })
    }

    /// Sets the maximum number of iterations (default 100). One iteration takes close to linear
    /// time in the number of edges; use `1` for a single pass of the multilevel scheme.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if `max_iterations` is zero.
    pub fn with_max_iterations(mut self, max_iterations: usize) -> Result<Self> {
        if max_iterations == 0 {
            return Err(GraphError::must_be_positive("max_iterations"));
        }
        self.max_iterations = max_iterations;
        Ok(self)
    }

    /// Sets the relative tolerance (default `1e-3`): iterations stop as soon as one improves the
    /// quality by at most `tolerance * max(1, |quality|)`. Use `0.0` to iterate until the quality
    /// no longer changes at all, which can take all the iterations on a graph without community
    /// structure.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if `tolerance` is negative, NaN or infinite.
    pub fn with_tolerance(mut self, tolerance: f64) -> Result<Self> {
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(GraphError::InvalidParameter {
                name: "tolerance",
                requirement: if tolerance.is_finite() {
                    ParameterRequirement::NonNegative
                } else {
                    ParameterRequirement::Finite
                },
            });
        }
        self.tolerance = tolerance;
        Ok(self)
    }
}

impl<G: UndirectedGraph, R: RngCore> ClusteringAlgorithm<G::Vertex> for LeidenClustering<'_, G, R> {
    /// Computes a partition of the vertices; an isolated vertex is a cluster of its own.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidWeight`] if an edge weight is negative, NaN or infinite.
    fn clustering(&self) -> Result<Clustering<G::Vertex>> {
        MultilevelCommunityClustering {
            graph: self.graph,
            resolution: self.resolution,
            variant: Variant {
                quality: self.quality,
                refinement: true,
                max_iterations: self.max_iterations,
                tolerance: self.tolerance,
            },
        }
        .run(&mut *self.rng.borrow_mut())
    }
}

/// A weighted undirected graph in compressed adjacency form. Nodes are numbered from zero.
/// Self-loops are kept apart from the adjacency lists.
struct Level {
    n: usize,
    start: Vec<usize>,
    nbr: Vec<usize>,
    wgt: Vec<f64>,
    /// Weight of the self-loop of a node; counted once.
    self_loop: Vec<f64>,
    /// Size of a node, used as node weight by the quality function.
    size: Vec<f64>,
}

impl Level {
    /// Builds a level from adjacency maps (neighbour lists keep their insertion order).
    fn of(adj: Vec<IndexMap<usize, f64>>, self_loop: Vec<f64>, size: Vec<f64>) -> Level {
        let n = adj.len();
        let mut start = Vec::with_capacity(n + 1);
        let mut nbr = Vec::new();
        let mut wgt = Vec::new();
        start.push(0);
        for a in &adj {
            for (&u, &w) in a {
                nbr.push(u);
                wgt.push(w);
            }
            start.push(nbr.len());
        }
        Level {
            n,
            start,
            nbr,
            wgt,
            self_loop,
            size,
        }
    }

    fn neighbours(&self, v: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        (self.start[v]..self.start[v + 1]).map(|i| (self.nbr[i], self.wgt[i]))
    }

    /// Collapses the nodes according to a partition with labels in `[0, k)`. Node sizes are
    /// summed.
    fn aggregate(&self, part: &[usize], k: usize) -> Level {
        let mut adj: Vec<IndexMap<usize, f64>> = vec![IndexMap::new(); k];
        let mut new_self = vec![0.0; k];
        let mut new_size = vec![0.0; k];
        for v in 0..self.n {
            let cv = part[v];
            new_size[cv] += self.size[v];
            new_self[cv] += self.self_loop[v];
            for (u, w) in self.neighbours(v) {
                if u < v {
                    continue; // every edge is seen from both endpoints
                }
                let cu = part[u];
                if cu == cv {
                    new_self[cv] += w;
                } else {
                    *adj[cv].entry(cu).or_insert(0.0) += w;
                    *adj[cu].entry(cv).or_insert(0.0) += w;
                }
            }
        }
        Level::of(adj, new_self, new_size)
    }
}

/// Common implementation of the multilevel community detection algorithms Louvain and Leiden.
///
/// Both repeat a fast local moving phase and an aggregation phase on a hierarchy of aggregate
/// graphs. They differ only in the partition that is aggregated and in the initial partition of
/// the next level: Louvain aggregates the communities and restarts from singletons, while Leiden
/// first refines the communities and starts the next level from the non-refined partition.
struct MultilevelCommunityClustering<'g, G: UndirectedGraph> {
    graph: &'g G,
    resolution: f64,
    variant: Variant,
}

impl<G: UndirectedGraph> MultilevelCommunityClustering<'_, G> {
    fn run<R: Rng>(&self, rng: &mut R) -> Result<Clustering<G::Vertex>> {
        let vertices: Vec<G::Vertex> = self.graph.vertices_cloned().collect();
        let n = vertices.len();
        if n == 0 {
            return Ok(Clustering::new(Vec::new()));
        }
        let level0 = self.build_level(&vertices)?;
        let total_strength: f64 = level0.size.iter().sum();
        let gamma = match self.variant.quality {
            Quality::Modularity => {
                if total_strength <= 0.0 {
                    return Ok(group(&vertices, &(0..n).collect::<Vec<_>>()));
                }
                self.resolution / total_strength
            }
            Quality::Cpm => self.resolution,
        };

        let mut state = State { gamma, rng };
        let mut comm: Vec<usize> = (0..n).collect();
        let mut best = state.quality(&level0, &comm);
        for _ in 0..self.variant.max_iterations {
            let next = state.iterate(&level0, &comm, self.variant.refinement);
            let q = state.quality(&level0, &next);
            if q <= best + self.variant.tolerance * best.abs().max(1.0) {
                break;
            }
            best = q;
            comm = next;
        }
        Ok(group(&vertices, &comm))
    }

    /// Builds the first level. For modularity the node size is its weighted degree, for CPM it
    /// is one.
    fn build_level(&self, vertices: &[G::Vertex]) -> Result<Level> {
        let g = self.graph;
        let n = vertices.len();
        let index: HashMap<&G::Vertex, usize> =
            vertices.iter().enumerate().map(|(i, v)| (v, i)).collect();
        let mut adj: Vec<IndexMap<usize, f64>> = vec![IndexMap::new(); n];
        let mut self_loop = vec![0.0; n];
        let mut strength = vec![0.0; n];
        for e in g.edges_cloned() {
            let w = g.edge_weight(&e).ok_or(GraphError::EdgeNotFound)?;
            if w.is_nan() {
                return Err(GraphError::InvalidWeight(WeightProblem::NaN));
            }
            if w < 0.0 {
                return Err(GraphError::InvalidWeight(WeightProblem::Negative));
            }
            if w.is_infinite() {
                return Err(GraphError::InvalidWeight(WeightProblem::NotFinite));
            }
            let (s, t) = (
                g.edge_source(&e).ok_or(GraphError::EdgeNotFound)?,
                g.edge_target(&e).ok_or(GraphError::EdgeNotFound)?,
            );
            let (u, v) = (
                *index.get(s).ok_or(GraphError::VertexNotFound)?,
                *index.get(t).ok_or(GraphError::VertexNotFound)?,
            );
            if w == 0.0 {
                continue; // a zero weight edge neither attracts nor connects
            }
            if u == v {
                self_loop[u] += w;
                strength[u] += 2.0 * w;
            } else {
                *adj[u].entry(v).or_insert(0.0) += w;
                *adj[v].entry(u).or_insert(0.0) += w;
                strength[u] += w;
                strength[v] += w;
            }
        }
        let size = match self.variant.quality {
            Quality::Modularity => strength,
            Quality::Cpm => vec![1.0; n],
        };
        Ok(Level::of(adj, self_loop, size))
    }
}

/// Clusters in the order of their first vertex.
fn group<V: Clone + Eq + std::hash::Hash>(vertices: &[V], comm: &[usize]) -> Clustering<V> {
    let mut by: IndexMap<usize, IndexSet<V>> = IndexMap::new();
    for (v, &c) in vertices.iter().zip(comm) {
        by.entry(c).or_default().insert(v.clone());
    }
    Clustering::new(by.into_values().collect())
}

/// The state of a single run.
struct State<'r, R> {
    /// Quality scaling: the gain of moving `v` to `C` is `w(v, C) - gamma * size(v) * size(C)`.
    gamma: f64,
    rng: &'r mut R,
}

impl<R: Rng> State<'_, R> {
    /// One full iteration over the hierarchy of aggregate graphs.
    ///
    /// `initial` is the starting partition of the original graph; the result is a partition of
    /// the original graph with labels in `[0, k)`.
    fn iterate(&mut self, level0: &Level, initial: &[usize], refinement: bool) -> Vec<usize> {
        let n0 = level0.n;
        // original node -> node of the current level
        let mut membership: Vec<usize> = (0..n0).collect();
        let mut owned: Option<Level> = None;
        let mut comm = initial.to_vec();
        relabel_in_place(&mut comm);

        loop {
            let level = owned.as_ref().unwrap_or(level0);
            self.move_nodes_fast(level, &mut comm);
            let k = relabel_in_place(&mut comm);
            if k == level.n {
                break; // every node is in its own community
            }
            let (refined, kr, next_comm) = if refinement {
                let mut refined = self.refine(level, &comm, k);
                let kr = relabel_in_place(&mut refined);
                if kr == level.n {
                    break; // refinement does not allow any further aggregation
                }
                let mut next_comm = vec![0; kr];
                for v in 0..level.n {
                    next_comm[refined[v]] = comm[v];
                }
                (refined, kr, next_comm)
            } else {
                (comm.clone(), k, (0..k).collect())
            };
            for m in &mut membership {
                *m = refined[*m];
            }
            owned = Some(level.aggregate(&refined, kr));
            comm = next_comm;
        }

        let mut result: Vec<usize> = membership.iter().map(|&m| comm[m]).collect();
        relabel_in_place(&mut result);
        result
    }

    /// Moves nodes between communities until no single move improves the quality. Only the
    /// neighbours of nodes that moved are revisited.
    fn move_nodes_fast(&mut self, g: &Level, comm: &mut [usize]) {
        let n = g.n;
        let gamma = self.gamma;
        let mut comm_size = vec![0.0; n];
        let mut comm_count = vec![0usize; n];
        for v in 0..n {
            comm_size[comm[v]] += g.size[v];
            comm_count[comm[v]] += 1;
        }
        let mut empty_comms: Vec<usize> = (0..n).filter(|&c| comm_count[c] == 0).collect();

        let mut queue: std::collections::VecDeque<usize> = self.shuffled_order(n).into();
        let mut in_queue = vec![true; n];

        let mut weight_to = vec![0.0; n];
        let mut touched = vec![false; n];
        let mut touched_list: Vec<usize> = Vec::new();

        while let Some(v) = queue.pop_front() {
            in_queue[v] = false;
            let old = comm[v];

            touched_list.clear();
            for (u, w) in g.neighbours(v) {
                let c = comm[u];
                if !touched[c] {
                    touched[c] = true;
                    touched_list.push(c);
                }
                weight_to[c] += w;
            }

            // isolate v
            comm_size[old] -= g.size[v];
            comm_count[old] -= 1;

            let mut best_comm = old;
            let mut best_gain = weight_to[old] - gamma * g.size[v] * comm_size[old];
            for &c in &touched_list {
                let gain = weight_to[c] - gamma * g.size[v] * comm_size[c];
                if gain > best_gain + EPS {
                    best_gain = gain;
                    best_comm = c;
                }
            }
            // moving to an empty community has a gain of zero
            if best_gain < -EPS && comm_count[old] > 0 {
                if let Some(c) = empty_comms.pop() {
                    best_comm = c;
                }
            }

            comm_size[best_comm] += g.size[v];
            comm_count[best_comm] += 1;
            if comm_count[old] == 0 && best_comm != old {
                empty_comms.push(old);
            }

            for &c in &touched_list {
                weight_to[c] = 0.0;
                touched[c] = false;
            }

            if best_comm != old {
                comm[v] = best_comm;
                for (u, _) in g.neighbours(v) {
                    if comm[u] != best_comm && !in_queue[u] {
                        queue.push_back(u);
                        in_queue[u] = true;
                    }
                }
            }
        }
    }

    /// Refines a partition with `k` communities. Inside each community, nodes start as singletons
    /// and are merged randomly into well-connected sub-communities. Merges never cross community
    /// boundaries. The labels of the result are unique but not necessarily consecutive.
    fn refine(&mut self, g: &Level, comm: &[usize], k: usize) -> Vec<usize> {
        let n = g.n;
        let gamma = self.gamma;
        let mut refined: Vec<usize> = (0..n).collect();
        let mut refined_size = g.size.clone();
        // w(C, S \ C) for a refined community C inside the community S
        let mut refined_external = vec![0.0; n];
        let mut refined_count = vec![1usize; n];

        let mut comm_size = vec![0.0; k];
        for v in 0..n {
            comm_size[comm[v]] += g.size[v];
        }
        // w(v, S \ v) for every node, with S the community of v
        for v in 0..n {
            refined_external[v] = g
                .neighbours(v)
                .filter(|&(u, _)| comm[u] == comm[v])
                .map(|(_, w)| w)
                .sum();
        }

        // group nodes by community, in random order inside a community
        let mut group_start = vec![0usize; k + 1];
        for v in 0..n {
            group_start[comm[v] + 1] += 1;
        }
        for c in 0..k {
            group_start[c + 1] += group_start[c];
        }
        let mut members = vec![0usize; n];
        let mut fill = group_start[..k].to_vec();
        for v in self.shuffled_order(n) {
            members[fill[comm[v]]] = v;
            fill[comm[v]] += 1;
        }

        let mut weight_to = vec![0.0; n];
        let mut touched = vec![false; n];
        let mut touched_list: Vec<usize> = Vec::new();
        let mut candidates: Vec<usize> = Vec::new();
        let mut gains: Vec<f64> = Vec::new();

        for c in 0..k {
            let size_s = comm_size[c];
            for &v in &members[group_start[c]..group_start[c + 1]] {
                if refined_count[refined[v]] != 1 {
                    continue; // already merged with another node
                }
                // v must be well connected to the rest of its community
                if refined_external[v] < gamma * g.size[v] * (size_s - g.size[v]) - EPS {
                    continue;
                }

                touched_list.clear();
                for (u, w) in g.neighbours(v) {
                    if comm[u] != c {
                        continue;
                    }
                    let r = refined[u];
                    if !touched[r] {
                        touched[r] = true;
                        touched_list.push(r);
                    }
                    weight_to[r] += w;
                }

                // candidates: staying alone, or joining a well-connected sub-community
                candidates.clear();
                gains.clear();
                candidates.push(refined[v]);
                gains.push(0.0);
                let mut max_gain = 0.0f64;
                for &r in &touched_list {
                    if r == refined[v] {
                        continue;
                    }
                    let well_connected = refined_external[r]
                        >= gamma * refined_size[r] * (size_s - refined_size[r]) - EPS;
                    if !well_connected {
                        continue;
                    }
                    let gain = weight_to[r] - gamma * g.size[v] * refined_size[r];
                    if gain >= 0.0 {
                        candidates.push(r);
                        gains.push(gain);
                        max_gain = max_gain.max(gain);
                    }
                }

                let mut chosen = candidates[0];
                if candidates.len() > 1 {
                    let mut total = 0.0;
                    for gain in &mut gains {
                        *gain = ((*gain - max_gain) / THETA).exp();
                        total += *gain;
                    }
                    let mut r = self.rng.random::<f64>() * total;
                    chosen = candidates[candidates.len() - 1];
                    for (&cand, &gain) in candidates.iter().zip(&gains) {
                        r -= gain;
                        if r < 0.0 {
                            chosen = cand;
                            break;
                        }
                    }
                }

                if chosen != refined[v] {
                    let from = refined[v];
                    let w_to_chosen = weight_to[chosen];
                    refined_external[chosen] =
                        refined_external[chosen] + refined_external[from] - 2.0 * w_to_chosen;
                    refined_size[chosen] += g.size[v];
                    refined_count[chosen] += 1;
                    refined_count[from] -= 1;
                    refined_size[from] = 0.0;
                    refined[v] = chosen;
                }

                for &r in &touched_list {
                    weight_to[r] = 0.0;
                    touched[r] = false;
                }
            }
        }
        refined
    }

    /// The quality of a partition: the sum over communities of the internal edge weight minus
    /// `gamma * size^2 / 2`.
    fn quality(&self, g: &Level, comm: &[usize]) -> f64 {
        let mut internal = vec![0.0; g.n];
        let mut size = vec![0.0; g.n];
        for v in 0..g.n {
            let c = comm[v];
            internal[c] += g.self_loop[v];
            size[c] += g.size[v];
            for (u, w) in g.neighbours(v) {
                if u > v && comm[u] == c {
                    internal[c] += w;
                }
            }
        }
        (0..g.n)
            .map(|c| internal[c] - self.gamma * size[c] * size[c] / 2.0)
            .sum()
    }

    /// A uniformly random permutation of `0..n` (Fisher–Yates).
    fn shuffled_order(&mut self, n: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = self.rng.random_range(0..=i);
            order.swap(i, j);
        }
        order
    }
}

/// Renumbers labels to `0..k` in order of first appearance and returns `k`. Labels must be
/// smaller than `a.len()`.
fn relabel_in_place(a: &mut [usize]) -> usize {
    let mut map = vec![usize::MAX; a.len()];
    let mut next = 0;
    for l in a.iter_mut() {
        if map[*l] == usize::MAX {
            map[*l] = next;
            next += 1;
        }
        *l = map[*l];
    }
    next
}
