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

//! Your own vertex and edge types.
//!
//! A graph stores whatever values you give it. This chapter shows three ways to keep
//! application data next to the structure: put it in the vertex, put it in the edge, or keep it
//! in a map beside the graph.
//!
//! # Vertices with data
//!
//! A vertex type must be `Clone + Eq + Hash`; two values that are equal are the same vertex. The
//! easiest design is a small, cheap-to-clone key such as an id, a `&str` or an `Rc<str>`, and
//! equality that looks only at the key:
//!
//! ```
//! use jgrapht::*;
//!
//! #[derive(Clone, Debug, PartialEq, Eq, Hash)]
//! struct City {
//!     name: &'static str,
//!     country: &'static str,
//! }
//!
//! let (athens, rome) = (City { name: "Athens", country: "GR" }, City { name: "Rome", country: "IT" });
//! let mut g = UGraph::<City>::simple();
//! g.add_vertices([athens.clone(), rome.clone()]);
//! g.add_edge(&athens, &rome)?;
//! assert_eq!(g.neighbor_list_of(&athens), [rome]);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! A vertex that is large or changes over time is better stored elsewhere and referred to by id
//! (see the next section).
//!
//! # Edges with data
//!
//! The default edge, [`DefaultEdge`], is a unique id handed out by the graph. When the edge *is*
//! the data (a road with a name, a transaction with an id), use your own edge type and add edges
//! with [`add_edge_with`](crate::GraphMut::add_edge_with):
//!
//! ```
//! use jgrapht::*;
//!
//! #[derive(Clone, Debug, PartialEq, Eq, Hash)]
//! struct Road {
//!     name: &'static str,
//! }
//!
//! // `without_edge_factory`: the graph never invents edges, you always supply one.
//! let mut g = UGraph::<u32, Road>::without_edge_factory(GraphType::simple().weighted(true));
//! g.add_vertices([1, 2, 3]);
//! g.add_edge_with(&1, &2, Road { name: "A1" })?;
//! g.add_edge_with(&2, &3, Road { name: "N7" })?;
//! g.set_edge_weight(&Road { name: "A1" }, 42.0)?;
//!
//! assert_eq!(g.edge_weight(&Road { name: "A1" }), Some(42.0));
//! let names: Vec<_> = g.edges_cloned().map(|r| r.name).collect();
//! assert_eq!(names, ["A1", "N7"]);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! Remember that edges are compared by value: two roads with the same name are the same edge,
//! so a graph that allows parallel edges needs a distinguishing field.
//!
//! The *weight* is stored by the graph, never inside the edge, so a weighted graph needs no special
//! edge class and you can change a weight without rebuilding the edge.
//!
//! # Data in a side table
//!
//! Often the simplest choice is to keep the graph small and the data in a `HashMap` keyed by
//! vertex or edge. The graph stays cheap to copy and algorithms need not know about your data.
//!
//! ```
//! use jgrapht::*;
//! use std::collections::HashMap;
//!
//! let mut g = DiGraph::<u32>::simple();
//! let mut label: HashMap<DefaultEdge, &str> = HashMap::new();
//! g.add_vertices(1..=3);
//! for (u, v, name) in [(1, 2, "login"), (2, 3, "checkout")] {
//!     let e = g.add_edge(&u, &v)?.unwrap();
//!     label.insert(e, name);
//! }
//! let e = *g.edge_between(&2, &3).unwrap();
//! assert_eq!(label[&e], "checkout");
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Weights that come from your data
//!
//! Algorithms read weights from the graph. When the weights you want live somewhere else, wrap the
//! graph in the [`AsWeighted`](crate::AsWeighted) view instead of copying it. The view borrows the
//! graph and shows the weights from your map:
//!
//! ```
//! use jgrapht::alg::shortestpath::{Dijkstra, ShortestPathAlgorithm};
//! use jgrapht::*;
//! use std::collections::HashMap;
//!
//! let mut g = DiGraph::<&str>::simple();
//! g.add_vertices(["home", "work", "gym"]);
//! let hw = g.add_edge(&"home", &"work")?.unwrap();
//! let hg = g.add_edge(&"home", &"gym")?.unwrap();
//! let gw = g.add_edge(&"gym", &"work")?.unwrap();
//!
//! // Travel time in minutes, kept outside the graph.
//! let minutes = HashMap::from([(hw, 30.0), (hg, 5.0), (gw, 10.0)]);
//! let timed = AsWeighted::new(&g, minutes);
//! let fastest = Dijkstra::new(&timed).path(&"home", &"work")?.unwrap();
//! assert_eq!(fastest.vertex_list(), ["home", "gym", "work"]);
//! assert_eq!(fastest.weight(), 15.0);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! Other views change what is *visible* without copying: [`MaskSubgraph`](crate::MaskSubgraph)
//! hides vertices and edges, [`EdgeReversed`](crate::EdgeReversed) flips directions and
//! [`AsUnweighted`](crate::AsUnweighted) treats every edge as weight `1.0`. See
//! [Views](crate::guide#views) in the guide.
//!
//! [`DefaultEdge`]: crate::DefaultEdge
