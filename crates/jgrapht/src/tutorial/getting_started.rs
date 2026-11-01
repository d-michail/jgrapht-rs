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

//! Getting started: from an empty graph to the cheapest route.
//!
//! In this chapter we model a small road network, ask it questions, find the cheapest route and
//! lay out the cheapest set of roads that keeps every city connected.
//!
//! # Add the dependency
//!
//! ```toml
//! [dependencies]
//! jgrapht = "1"
//! ```
//!
//! and bring the common names into scope with `use jgrapht::*;`. The examples below also use the
//! algorithm modules by their full path, so you can see where everything lives.
//!
//! # Creating a graph
//!
//! A graph needs three decisions: are the edges directed, may it contain loops or parallel edges,
//! and does it carry weights. Roads go both ways, there is at most one road between two cities,
//! and roads have lengths, so we want an undirected, simple, weighted graph:
//!
//! ```
//! use jgrapht::*;
//!
//! let mut roads = UGraph::<&str>::simple().weighted();
//! ```
//!
//! `UGraph` is the undirected graph and `DiGraph` the directed one. `simple()` forbids loops and
//! parallel edges (`multi()`, `with_loops()` and `pseudo()` allow them); `weighted()` adds edge
//! weights. The vertex type is the generic argument: here `&str`, but any `Clone + Eq + Hash`
//! type works.
//!
//! # Adding vertices and edges
//!
//! ```
//! use jgrapht::*;
//!
//! let mut roads = UGraph::<&str>::simple().weighted();
//! roads.add_vertices(["Athens", "Patras", "Larissa", "Volos"]);
//!
//! roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! roads.add_weighted_edge(&"Athens", &"Larissa", 350.0)?;
//! roads.add_weighted_edge(&"Larissa", &"Volos", 60.0)?;
//! roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//!
//! // A road to a city that does not exist is an error, not a silent new vertex.
//! assert_eq!(
//!     roads.add_weighted_edge(&"Athens", &"Sparta", 1.0).unwrap_err(),
//!     GraphError::VertexNotFound,
//! );
//! # Ok::<(), GraphError>(())
//! ```
//!
//! Adding an edge returns a `Result`: the graph can refuse a request (an unknown city here) and
//! says why, and the `?` operator passes the error on. `Ok(Some(edge))` is a new edge and
//! `Ok(None)` means a simple graph already had it. If you are building a graph from an edge list
//! and want the vertices created on the way, use `add_edge_with_vertices(u, v)`.
//!
//! # Asking questions
//!
//! ```
//! # use jgrapht::*;
//! # let mut roads = UGraph::<&str>::simple().weighted();
//! # roads.add_vertices(["Athens", "Patras", "Larissa", "Volos"]);
//! # roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Larissa", 350.0)?;
//! # roads.add_weighted_edge(&"Larissa", &"Volos", 60.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//! assert_eq!((roads.vertex_count(), roads.edge_count()), (4, 4));
//! assert_eq!(roads.degree_of(&"Athens"), 3);
//!
//! // `neighbor_list_of` gives an owned list (`neighbors_of` is the lazy iterator); the order is
//! // the insertion order.
//! assert_eq!(roads.neighbor_list_of(&"Athens"), ["Patras", "Larissa", "Volos"]);
//!
//! // Edges are values too. Look one up, then ask for its endpoints and weight.
//! let road = *roads.edge_between(&"Larissa", &"Volos").unwrap();
//! assert_eq!(roads.edge_weight(&road), Some(60.0));
//! assert_eq!(roads.edge_endpoints(&road), Some((&"Larissa", &"Volos")));
//!
//! // Questions about something that is not there are answered with `None`, not a panic.
//! assert!(roads.edge_between(&"Patras", &"Volos").is_none());
//! assert_eq!(roads.degree_of(&"Sparta"), 0);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Finding the cheapest route
//!
//! Algorithms are types or functions in [`alg`](crate::alg). [`Dijkstra`] borrows the graph;
//! `path` returns the route as a [`GraphWalk`] with the vertices, the edges and the total
//! weight.
//!
//! ```
//! use jgrapht::alg::shortestpath::{Dijkstra, ShortestPathAlgorithm};
//! # use jgrapht::*;
//! # let mut roads = UGraph::<&str>::simple().weighted();
//! # roads.add_vertices(["Athens", "Patras", "Larissa", "Volos", "Ioannina"]);
//! # roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Larissa", 350.0)?;
//! # roads.add_weighted_edge(&"Larissa", &"Volos", 60.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//!
//! let route = Dijkstra::new(&roads)
//!     .path(&"Patras", &"Volos")?
//!     .expect("Volos is reachable from Patras");
//! assert_eq!(route.vertex_list(), ["Patras", "Athens", "Volos"]);
//! assert_eq!(route.weight(), 545.0);
//!
//! // No road leads to Ioannina. That is a normal answer, so it is `None`, not an error and
//! // not an infinite weight.
//! assert!(Dijkstra::new(&roads).path(&"Patras", &"Ioannina")?.is_none());
//!
//! // A start city that is not in the graph at all *is* an error.
//! assert_eq!(
//!     Dijkstra::new(&roads).path(&"Sparta", &"Patras").unwrap_err(),
//!     GraphError::VertexNotFound,
//! );
//! # Ok::<(), GraphError>(())
//! ```
//!
//! Three outcomes, three types: a route (`Some`), no route (`None`) and a call that could not be
//! answered (`Err`). The same pattern repeats across the library; see
//! [Algorithms](super::algorithms).
//!
//! To get the distances from one city to all others in one pass, ask for
//! [`single_source`](crate::alg::shortestpath::ShortestPathAlgorithm::single_source):
//!
//! ```
//! use jgrapht::alg::shortestpath::{Dijkstra, ShortestPathAlgorithm};
//! # use jgrapht::*;
//! # let mut roads = UGraph::<&str>::simple().weighted();
//! # roads.add_vertices(["Athens", "Patras", "Larissa", "Volos"]);
//! # roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Larissa", 350.0)?;
//! # roads.add_weighted_edge(&"Larissa", &"Volos", 60.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//!
//! let from_athens = Dijkstra::new(&roads).single_source(&"Athens")?;
//! assert_eq!(from_athens.weight(&"Larissa"), Some(350.0));
//! assert_eq!(from_athens.weight(&"Volos"), Some(330.0));
//! assert_eq!(from_athens.path(&"Larissa").unwrap().length(), 1);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Connecting every city cheaply
//!
//! A minimum spanning tree keeps the graph connected with the least total weight.
//! [`kruskal`](crate::alg::spanning::kruskal) returns the chosen edges and their weight as a
//! plain struct:
//!
//! ```
//! use jgrapht::alg::spanning::kruskal;
//! # use jgrapht::*;
//! # let mut roads = UGraph::<&str>::simple().weighted();
//! # roads.add_vertices(["Athens", "Patras", "Larissa", "Volos"]);
//! # roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Larissa", 350.0)?;
//! # roads.add_weighted_edge(&"Larissa", &"Volos", 60.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//!
//! let tree = kruskal(&roads);
//! assert_eq!(tree.edges.len(), 3);
//! assert_eq!(tree.weight, 215.0 + 330.0 + 60.0);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Changing the graph
//!
//! Edges and vertices can be removed. Removing a vertex removes its edges, and removing what is not
//! there is a no-op that reports `false`:
//!
//! ```
//! # use jgrapht::*;
//! # let mut roads = UGraph::<&str>::simple().weighted();
//! # roads.add_vertices(["Athens", "Patras", "Larissa", "Volos"]);
//! # roads.add_weighted_edge(&"Athens", &"Patras", 215.0)?;
//! # roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?;
//! assert!(roads.remove_vertex(&"Athens"));
//! assert_eq!(roads.edge_count(), 0);
//! assert!(!roads.remove_vertex(&"Athens"));
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Where next
//!
//! * [Custom types](super::custom_types) for vertices and edges that carry your own data.
//! * [Algorithms](super::algorithms) for the conventions all algorithms share.
//! * The [cookbook](crate::cookbook) for recipes (components, PageRank, matching, tours, ...).
//! * The [guide](crate::guide) for views, traversals, generators and performance.
//!
//! [`Dijkstra`]: crate::alg::shortestpath::Dijkstra
//! [`GraphWalk`]: crate::GraphWalk
