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

//! Compact graphs for large inputs.
//!
//! The default graphs (`UGraph`, `DiGraph`) are flexible: any vertex type, vertices and edges can
//! be added and removed. When your vertices are the integers `0..n`, the graph is built once and
//! never changes, and it is large, the *sparse* graphs in [`graph::sparse`](crate::graph::sparse)
//! store it in compressed sparse rows: two integers per edge and no hash map.
//!
//! # Building a sparse graph
//!
//! The constructor takes the number of vertices and the edge list. Edge `i` is the `i`-th pair.
//!
//! ```
//! use jgrapht::graph::sparse::SparseIntUndirectedGraph;
//! use jgrapht::*;
//!
//! //  0 - 1 - 2
//! //      |
//! //      3
//! let g = SparseIntUndirectedGraph::new(4, &[(0, 1), (1, 2), (1, 3)])?;
//! assert_eq!((g.vertex_count(), g.edge_count()), (4, 3));
//! assert_eq!(g.degree_of(&1), 3);
//! assert_eq!(g.edge_endpoints(&2), Some((&1, &3))); // edge 2 is the third pair
//! # Ok::<(), GraphError>(())
//! ```
//!
//! A pair that mentions a vertex `>= n` is an error, reported when the graph is built.
//!
//! ```
//! use jgrapht::graph::sparse::SparseIntUndirectedGraph;
//!
//! assert!(SparseIntUndirectedGraph::new(2, &[(0, 5)]).is_err());
//! ```
//!
//! # Weights and directions
//!
//! Directed graphs and weighted graphs have their own types. A weighted edge is a
//! `(source, target, weight)` triple.
//!
//! ```
//! use jgrapht::alg::shortestpath::{Dijkstra, ShortestPathAlgorithm};
//! use jgrapht::graph::sparse::SparseIntUndirectedWeightedGraph;
//! use jgrapht::*;
//!
//! let g = SparseIntUndirectedWeightedGraph::new(
//!     4,
//!     &[(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (0, 3, 10.0)],
//! )?;
//! let path = Dijkstra::new(&g).path(&0, &3)?.unwrap();
//! assert_eq!(path.vertex_list(), [0, 1, 2, 3]);
//! assert_eq!(path.weight(), 3.0);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! The same algorithms run on both kinds of graph: they are written against the
//! [`Graph`](crate::Graph) traits, not a concrete type.
//!
//! # Choosing what to store
//!
//! The directed sparse graphs take a type parameter that says whether the reverse index (incoming
//! edges) is built:
//!
//! * `FullIncoming` supports `in_degree`, incoming edges and every algorithm that walks edges
//!   backwards (PageRank, strong connectivity by Kosaraju, bidirectional search, ...).
//! * `NoIncoming` is smaller and supports forward queries only.
//!
//! This is a compile-time choice: an algorithm that needs incoming edges asks for
//! [`IncomingGraph`](crate::IncomingGraph), and a `NoIncoming` graph is rejected by the compiler
//! rather than by a run-time error.
//!
//! ```
//! use jgrapht::alg::scoring::pagerank;
//! use jgrapht::graph::sparse::{FullIncoming, SparseIntDirectedGraph};
//! use jgrapht::*;
//!
//! let g = SparseIntDirectedGraph::<FullIncoming>::from_edges(3, &[(0, 1), (1, 2), (2, 0)])?;
//! assert_eq!(g.in_degree_of(&0), 1);
//! let rank = pagerank(&g, 0.85, 100, 1e-9);
//! assert!((rank[&0] - 1.0 / 3.0).abs() < 1e-6); // a ring: every vertex equal
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # From a general graph to a sparse one
//!
//! A mutable graph is the convenient place to *build* a graph from names. Once it is finished,
//! number the vertices and build the compact copy:
//!
//! ```
//! use jgrapht::graph::sparse::SparseIntUndirectedGraph;
//! use jgrapht::*;
//!
//! let mut names = UGraph::<&str>::simple();
//! names.add_edge_with_vertices("a", "b")?;
//! names.add_edge_with_vertices("b", "c")?;
//!
//! let ids: Vec<&str> = names.vertices_cloned().collect(); // position = new vertex number
//! let index = |v: &str| ids.iter().position(|x| *x == v).unwrap();
//! let edges: Vec<(usize, usize)> = names
//!     .edges_cloned()
//!     .map(|e| {
//!         let (u, v) = names.edge_endpoints(&e).unwrap();
//!         (index(u), index(v))
//!     })
//!     .collect();
//! let compact = SparseIntUndirectedGraph::new(ids.len(), &edges)?;
//! assert_eq!(compact.edge_count(), 2);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # When to use which
//!
//! | You have | Use |
//! |---|---|
//! | arbitrary vertex values, a graph that changes | `UGraph` / `DiGraph` |
//! | integer vertices, a fixed graph, many edges | `graph::sparse` |
//! | integer vertices and a graph that changes | `graph::map` |
//!
//! The [performance notes](crate::guide#performance) of the guide give the memory per edge.
