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

//! Brute-force oracle for the k-shortest-path tests on multigraphs and pseudographs, shared by
//! the ports of `YenKShortestPathTest` and `BoundedPrunedYenKShortestPathTest`.

use jgrapht::graph::IncidenceGraph;
use jgrapht::{DefaultEdge, DiGraph, Graph, GraphExt, GraphMut, GraphMutExt, GraphWalk, UGraph};
use rand::Rng;
use std::collections::HashSet;

/// A small random graph that can contain parallel edges, in one of the four kinds of the upstream
/// tests: directed or undirected, multigraph or pseudograph.
pub enum RandomMultigraph {
    Directed(DiGraph<u32>),
    Undirected(UGraph<u32>),
}

/// `getRandomMultigraph`: `kind` is 0 for a directed multigraph, 1 for an undirected multigraph,
/// 2 for a directed pseudograph and 3 for an undirected pseudograph. Weights are small integers
/// so that many paths have equal weight.
pub fn random_multigraph(rng: &mut impl Rng, kind: usize) -> RandomMultigraph {
    let loops = kind >= 2;
    let n = 2 + rng.random_range(0..6u32);
    let m = rng.random_range(0..19);
    let mut edges = Vec::new();
    for _ in 0..m {
        let u = rng.random_range(0..n);
        let v = rng.random_range(0..n);
        if u != v || loops {
            edges.push((u, v, rng.random_range(0..3) as f64));
        }
    }
    fn build<G: GraphMut<Vertex = u32, Edge = DefaultEdge>>(
        mut graph: G,
        n: u32,
        edges: &[(u32, u32, f64)],
    ) -> G {
        graph.add_vertices(0..n);
        for &(u, v, w) in edges {
            graph.add_weighted_edge(&u, &v, w).unwrap().unwrap();
        }
        graph
    }
    match kind {
        0 => RandomMultigraph::Directed(build(DiGraph::multi().weighted(), n, &edges)),
        1 => RandomMultigraph::Undirected(build(UGraph::multi().weighted(), n, &edges)),
        2 => RandomMultigraph::Directed(build(DiGraph::pseudo().weighted(), n, &edges)),
        _ => RandomMultigraph::Undirected(build(UGraph::pseudo().weighted(), n, &edges)),
    }
}

/// Sorted weights of all simple `source`-`sink` paths, enumerated by a depth-first search over
/// the edges of the graph.
pub fn all_simple_path_weights<G>(graph: &G, source: u32, sink: u32) -> Vec<f64>
where
    G: Graph<Vertex = u32, Edge = DefaultEdge> + IncidenceGraph,
{
    fn collect<G>(
        graph: &G,
        vertex: u32,
        sink: u32,
        weight: f64,
        visited: &mut HashSet<u32>,
        weights: &mut Vec<f64>,
    ) where
        G: Graph<Vertex = u32, Edge = DefaultEdge> + IncidenceGraph,
    {
        if vertex == sink {
            weights.push(weight);
            return;
        }
        for (edge, &next) in graph.outgoing_of(&vertex) {
            if visited.insert(next) {
                collect(
                    graph,
                    next,
                    sink,
                    weight + graph.weight_of(edge),
                    visited,
                    weights,
                );
                visited.remove(&next);
            }
        }
    }
    let mut weights = Vec::new();
    let mut visited = HashSet::from([source]);
    collect(graph, source, sink, 0.0, &mut visited, &mut weights);
    weights.sort_by(f64::total_cmp);
    weights
}

/// `assertIsPrefixOfAllSimplePaths`: `paths` are distinct simple `source`-`sink` paths whose
/// weights are the smallest weights among all such paths, in non-decreasing order. Paths are
/// identified by their edges.
pub fn assert_is_prefix_of_all_simple_paths<G>(
    graph: &G,
    source: u32,
    sink: u32,
    paths: &[GraphWalk<u32, DefaultEdge>],
    label: &str,
) where
    G: Graph<Vertex = u32, Edge = DefaultEdge> + IncidenceGraph,
{
    let expected = all_simple_path_weights(graph, source, sink);
    assert!(paths.len() <= expected.len(), "{label}: too many paths");
    let mut edge_lists = HashSet::new();
    for (i, path) in paths.iter().enumerate() {
        assert!(
            (expected[i] - path.weight()).abs() <= 1e-9,
            "{label}: weight of path {i}"
        );
        assert!(path.is_valid(graph), "{label}: path {i} is not a walk");
        let vertices: HashSet<_> = path.vertex_list().iter().collect();
        assert_eq!(
            vertices.len(),
            path.vertex_list().len(),
            "{label}: path {i} is not simple"
        );
        assert!(
            edge_lists.insert(path.edge_list().to_vec()),
            "{label}: duplicate path {i}"
        );
    }
}
