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

//! The conventions every algorithm follows.
//!
//! Once you have used two algorithms you can guess how the third works. This chapter spells the
//! conventions out so that you can read the rest of the API with confidence.
//!
//! # Results are values
//!
//! A computation returns its result. There is no object that you must "run" before you may call
//! getters, and no field that holds garbage until then.
//!
//! | Problem | Call | Result |
//! |---|---|---|
//! | cheapest route | `Dijkstra::new(&g).path(&s, &t)` | `Result<Option<GraphWalk>>` |
//! | spanning tree | `kruskal(&g)` | `SpanningTree { edges, weight }` |
//! | colouring | `greedy_coloring(&g)` | `Coloring { colors, count }` |
//! | maximum flow | `Dinic::new(&g)?.maximum_flow(&s, &t)?` | `MaximumFlow` (value, edge flows, cut) |
//! | matching | `HopcroftKarp::new(&g, a, b)?.matching()?` | `Matching` |
//! | components | `connected_components(&g)` | `Vec<Vec<V>>` |
//! | centrality | `pagerank(&g, 0.85, 100, 1e-9)` | `HashMap<V, f64>` |
//!
//! Results own their data and do not borrow the graph, so you can keep them after the graph
//! changes or is dropped.
//!
//! # Absent is `None`, failure is `Err`
//!
//! ```
//! use jgrapht::alg::shortestpath::{BellmanFord, Dijkstra, ShortestPathAlgorithm};
//! use jgrapht::*;
//!
//! let mut g = DiGraph::<u32>::simple().weighted();
//! g.add_vertices(0..4);
//! g.add_weighted_edge(&0, &1, 1.0)?;
//!
//! // Not reachable: an ordinary answer.
//! assert!(Dijkstra::new(&g).path(&0, &3)?.is_none());
//!
//! // Not a vertex: the caller made a mistake.
//! assert!(matches!(Dijkstra::new(&g).path(&99, &0), Err(GraphError::VertexNotFound)));
//!
//! // The graph breaks the algorithm's precondition: a typed error you can match.
//! g.add_weighted_edge(&1, &2, -3.0)?;
//! g.add_weighted_edge(&2, &1, 1.0)?; // 1 -> 2 -> 1 costs -2: a negative cycle
//! assert!(matches!(Dijkstra::new(&g).path(&0, &2), Err(GraphError::InvalidWeight(_))));
//! assert!(matches!(BellmanFord::new(&g).path(&0, &2), Err(GraphError::NegativeCycle)));
//! # Ok::<(), GraphError>(())
//! ```
//!
//! Never compare against infinity or `-1`, and never inspect an error message: match the variant of
//! [`GraphError`](crate::GraphError) instead. Errors are `#[non_exhaustive]`, so keep a wildcard
//! arm.
//!
//! # Capabilities are trait bounds
//!
//! An algorithm states the narrowest graph capability it uses. You see it in the signature:
//!
//! * `G: Graph` reads the graph.
//! * `G: DirectedGraph` or `UndirectedGraph` needs a particular direction.
//! * `G: OutgoingGraph` / `IncomingGraph` / `IncidenceGraph` need edge lists at a vertex.
//!
//! A graph that cannot offer a capability does not implement the trait, so the call does not
//! compile; there is no "unsupported operation" at run time. Strongly connected components make
//! no sense on an undirected graph, and the compiler says so:
//!
//! ```compile_fail
//! use jgrapht::alg::connectivity::strongly_connected_components;
//! use jgrapht::*;
//!
//! let g = UGraph::<u32>::simple();
//! strongly_connected_components(&g); // error: `UGraph<u32>` is not a `DirectedGraph`
//! ```
//!
//! # Data-dependent preconditions are run-time errors
//!
//! Whether weights are non-negative, a graph is bipartite or a flow network has a unique source
//! cannot be seen by the type system. Constructors check what is cheap to check and return
//! `Result`, so that the method that follows cannot fail for that reason:
//!
//! ```
//! use jgrapht::alg::flow::{Dinic, MaximumFlowAlgorithm};
//! use jgrapht::*;
//!
//! let mut net = DiGraph::<u32>::simple().weighted();
//! net.add_vertices(0..2);
//! net.add_weighted_edge(&0, &1, -1.0)?;
//! // A negative capacity is rejected up front, by the constructor.
//! assert!(Dinic::new(&net).is_err());
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Choosing among algorithms
//!
//! Many problems have several algorithms with the same signature, so you can swap one for another
//! with one line. The module page of each area ([`shortestpath`](crate::alg::shortestpath),
//! [`flow`](crate::alg::flow), [`matching`](crate::alg::matching), ...) has a table that says which
//! to use when.
//!
//! ```
//! use jgrapht::alg::flow::{BoykovKolmogorov, Dinic, EdmondsKarp, MaximumFlowAlgorithm, PushRelabel};
//! use jgrapht::*;
//!
//! let mut net = DiGraph::<u32>::simple().weighted();
//! net.add_vertices(0..4);
//! for (u, v, c) in [(0, 1, 3.0), (0, 2, 2.0), (1, 3, 2.0), (2, 3, 3.0), (1, 2, 1.0)] {
//!     net.add_weighted_edge(&u, &v, c)?;
//! }
//! let values = [
//!     EdmondsKarp::new(&net)?.maximum_flow(&0, &3)?.value(),
//!     Dinic::new(&net)?.maximum_flow(&0, &3)?.value(),
//!     PushRelabel::new(&net)?.maximum_flow(&0, &3)?.value(),
//!     BoykovKolmogorov::new(&net)?.maximum_flow(&0, &3)?.value(),
//! ];
//! assert_eq!(values, [5.0; 4]);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Randomness and ordering
//!
//! Randomised algorithms take any `rand::RngCore`; seed it for reproducible runs. Iteration order
//! and tie-breaking follow insertion order, so the same input gives the same output.
//!
//! # Performance
//!
//! Algorithms index the graph once and then work on arrays, so they are most efficient on a
//! graph that does not change while they run. Constructing an algorithm object is cheap; reuse it
//! for several queries when it offers `single_source` or `all_pairs` methods instead of
//! repeating `path` for each pair.
