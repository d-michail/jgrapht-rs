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
//! Recipes: short, complete programs for common tasks.
//!
//! Each recipe states a problem, solves it with a few calls and checks the answer with
//! assertions, so it is compiled and run as a doctest. The [`guide`](crate::guide) explains the
//! concepts; the [`tutorial`](crate::tutorial) builds one application step by step. Look here when
//! you know what you want to compute.
//!
//! | I want to ... | Recipe |
//! |---|---|
//! | split a network into islands, or find its strongly connected parts | [Connected components](#connected-components) |
//! | connect everything as cheaply as possible | [Minimum spanning tree](#minimum-spanning-tree) |
//! | rank pages, people or routers by importance | [PageRank](#pagerank) |
//! | find communities | [Communities](#communities) |
//! | schedule conflicting jobs on few machines | [Colouring](#colouring) |
//! | find the groups where everybody knows everybody | [Cliques](#cliques) |
//! | watch every road with few cameras | [Vertex cover](#vertex-cover) |
//! | pair up workers and tasks | [Matching](#matching) |
//! | visit every city once | [Travelling salesman](#travelling-salesman) |
//! | order tasks by their dependencies | [Dependencies](#dependencies) |
//! | test an algorithm on a random graph | [Random graphs](#random-graphs) |
//! | find the bottleneck of a network | [Maximum flow](#maximum-flow-and-minimum-cut) |
//!
//! # Connected components
//!
//! [`connected_components`](crate::alg::connectivity::connected_components) ignores the direction
//! of edges; [`strongly_connected_components`](crate::alg::connectivity::strongly_connected_components)
//! respects it. Each component is a list of its vertices. For a directed graph,
//! [`condensation`](crate::alg::connectivity::condensation) contracts every strong component to
//! one vertex and gives an acyclic graph.
//!
//! ```
//! use jgrapht::alg::connectivity::{condensation, connected_components, strongly_connected_components};
//! use jgrapht::*;
//!
//! let mut friends = UGraph::<&str>::simple();
//! friends.add_edge_with_vertices("ann", "bob")?;
//! friends.add_edge_with_vertices("bob", "cy")?;
//! friends.add_edge_with_vertices("dee", "eli")?;
//! friends.add_vertex("fay");
//! let mut groups = connected_components(&friends);
//! assert_eq!(groups.len(), 3);
//! groups.sort_by_key(|c| std::cmp::Reverse(c.len()));
//! assert_eq!(groups[0].len(), 3); // ann, bob and cy
//!
//! // Pages that link to each other in a cycle form a strong component.
//! let mut web = DiGraph::<u32>::simple();
//! for (u, v) in [(1, 2), (2, 3), (3, 1), (3, 4)] {
//!     web.add_edge_with_vertices(u, v)?;
//! }
//! assert_eq!(strongly_connected_components(&web).len(), 2);
//! let (dag, members) = condensation(&web);
//! assert_eq!(dag.vertex_count(), 2);
//! assert_eq!(members.iter().map(Vec::len).sum::<usize>(), 4);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Minimum spanning tree
//!
//! [`kruskal`](crate::alg::spanning::kruskal), [`prim`](crate::alg::spanning::prim) and
//! [`boruvka`](crate::alg::spanning::boruvka) return a
//! [`SpanningTree`](crate::alg::spanning::SpanningTree) with the chosen edges and their total
//! weight. On a disconnected graph the result is a spanning forest.
//!
//! ```
//! use jgrapht::alg::spanning::{kruskal, prim};
//! use jgrapht::*;
//!
//! // Cost of laying cable between five offices.
//! let mut g = UGraph::<char>::simple().weighted();
//! g.add_vertices("abcde".chars());
//! for (u, v, cost) in [('a', 'b', 4.0), ('a', 'c', 1.0), ('b', 'c', 2.0), ('b', 'd', 5.0), ('c', 'd', 8.0), ('d', 'e', 3.0)] {
//!     g.add_weighted_edge(&u, &v, cost)?;
//! }
//! let tree = kruskal(&g);
//! assert_eq!(tree.weight, 11.0);
//! assert_eq!(tree.edges.len(), 4); // n - 1 edges
//! assert_eq!(prim(&g).weight, tree.weight);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # PageRank
//!
//! Centrality measures live in [`alg::scoring`](crate::alg::scoring). Each returns a map from
//! vertex to score.
//!
//! ```
//! use jgrapht::alg::scoring::pagerank;
//! use jgrapht::*;
//!
//! let mut web = DiGraph::<&str>::simple();
//! for (from, to) in [("home", "docs"), ("home", "blog"), ("blog", "docs"), ("docs", "home"), ("about", "docs")] {
//!     web.add_edge_with_vertices(from, to)?;
//! }
//! let rank = pagerank(&web, 0.85, 100, 1e-9);
//! let best = rank.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
//! assert_eq!(*best, "docs"); // everybody links to it
//! assert!((rank.values().sum::<f64>() - 1.0).abs() < 1e-6);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Communities
//!
//! [`label_propagation`](crate::alg::clustering::label_propagation) is a fast randomised
//! heuristic, so it takes a random number generator; seed it for reproducible runs.
//! [`GreedyModularityAlgorithm`](crate::alg::clustering::GreedyModularityAlgorithm) and
//! [`GirvanNewmanClustering`](crate::alg::clustering::GirvanNewmanClustering) are deterministic alternatives.
//! When a vertex may belong to several communities,
//! [`OverlappingClustering`](crate::alg::clustering::OverlappingClustering) returns overlapping
//! clusters.
//!
//! ```
//! use jgrapht::alg::clustering::label_propagation;
//! use jgrapht::*;
//! use rand::SeedableRng;
//! use rand::rngs::StdRng;
//!
//! // Two triangles joined by a single edge.
//! let mut g = UGraph::<u32>::simple();
//! for (u, v) in [(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)] {
//!     g.add_edge_with_vertices(u, v)?;
//! }
//! let communities = label_propagation(&g, 20, &mut StdRng::seed_from_u64(7));
//! assert!(communities.len() <= 2);
//! assert_eq!(communities.iter().map(Vec::len).sum::<usize>(), 6);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Colouring
//!
//! A colouring gives adjacent vertices different colours; the number of colours is the number of
//! machines, time slots or frequencies you need. Finding the minimum is hard, so there are
//! heuristics ([`greedy_coloring`](crate::alg::color::greedy_coloring),
//! [`saturation_degree_coloring`](crate::alg::color::saturation_degree_coloring), ...) and an
//! exact backtracking search ([`BrownBacktrackColoring`](crate::alg::color::BrownBacktrackColoring)).
//!
//! ```
//! use jgrapht::alg::color::{is_proper_coloring, saturation_degree_coloring};
//! use jgrapht::*;
//!
//! // Exams that share a student cannot be held at the same time.
//! let mut conflicts = UGraph::<&str>::simple();
//! for (a, b) in [("maths", "physics"), ("physics", "chemistry"), ("maths", "chemistry"), ("chemistry", "art")] {
//!     conflicts.add_edge_with_vertices(a, b)?;
//! }
//! let slots = saturation_degree_coloring(&conflicts);
//! assert_eq!(slots.count, 3);
//! assert!(is_proper_coloring(&conflicts, &slots.colors));
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Cliques
//!
//! ```
//! use jgrapht::alg::clique::{maximal_cliques, maximum_clique};
//! use jgrapht::*;
//!
//! let mut g = UGraph::<u32>::simple();
//! for (u, v) in [(1, 2), (1, 3), (2, 3), (3, 4), (4, 5), (3, 5), (2, 4)] {
//!     g.add_edge_with_vertices(u, v)?;
//! }
//! assert_eq!(maximum_clique(&g).len(), 3); // for example {2, 3, 4}
//! assert!(maximal_cliques(&g).len() >= 2);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Vertex cover
//!
//! A vertex cover touches every edge. [`greedy_vertex_cover`](crate::alg::cover::greedy_vertex_cover)
//! and [`two_approximation_vertex_cover`](crate::alg::cover::two_approximation_vertex_cover) are
//! heuristics; on a bipartite graph [`bipartite_vertex_cover`](crate::alg::cover::bipartite_vertex_cover)
//! is exact.
//!
//! ```
//! use jgrapht::alg::cover::{greedy_vertex_cover, is_vertex_cover};
//! use jgrapht::*;
//!
//! // A star: one camera in the middle watches all roads.
//! let mut g = UGraph::<u32>::simple();
//! for leaf in 1..=5 {
//!     g.add_edge_with_vertices(0, leaf)?;
//! }
//! let cover = greedy_vertex_cover(&g);
//! assert!(is_vertex_cover(&g, &cover.vertices));
//! assert_eq!(cover.vertices, [0]);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Matching
//!
//! A matching is a set of edges that share no vertex. Algorithms implement
//! [`MatchingAlgorithm`](crate::alg::matching::MatchingAlgorithm) and return a
//! [`Matching`](crate::alg::matching::Matching). [`HopcroftKarp`](crate::alg::matching::HopcroftKarp)
//! needs the two sides of a bipartite graph; [`SparseEdmonds`](crate::alg::matching::SparseEdmonds)
//! works on any undirected graph.
//!
//! ```
//! use jgrapht::alg::matching::{HopcroftKarp, MatchingAlgorithm};
//! use jgrapht::*;
//!
//! let workers = ["ann", "bob", "cy"];
//! let tasks = ["build", "test", "ship"];
//! let mut g = UGraph::<&str>::simple();
//! g.add_vertices(workers);
//! g.add_vertices(tasks);
//! for (w, t) in [("ann", "build"), ("ann", "test"), ("bob", "build"), ("cy", "test"), ("cy", "ship")] {
//!     g.add_edge(&w, &t)?;
//! }
//! let assignment = HopcroftKarp::new(&g, workers, tasks)?.matching()?;
//! assert_eq!(assignment.len(), 3);
//! assert!(assignment.is_perfect());
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Travelling salesman
//!
//! Tour algorithms implement [`HamiltonianCycleAlgorithm`](crate::alg::tour::HamiltonianCycleAlgorithm)
//! and return the tour as a closed [`GraphWalk`](crate::GraphWalk), or `None` when the graph has
//! no tour. [`Christofides`](crate::alg::tour::Christofides) is a 1.5-approximation for metric
//! instances; [`TwoOptHeuristicTsp`](crate::alg::tour::TwoOptHeuristicTsp) improves a tour.
//!
//! ```
//! use jgrapht::alg::tour::{Christofides, HamiltonianCycleAlgorithm};
//! use jgrapht::generate::{Complete, GraphGenerator};
//! use jgrapht::*;
//!
//! // Five points on a line: the optimal tour has length 2 * (4 - 0) = 8.
//! let mut g = UGraph::<usize>::simple().weighted().with_vertex_factory(|i| i as usize);
//! Complete(5).generate_default(&mut g)?;
//! for e in g.edges_cloned().collect::<Vec<_>>() {
//!     let (u, v) = g.edge_endpoints(&e).map(|(u, v)| (*u, *v)).unwrap();
//!     g.set_edge_weight(&e, u.abs_diff(v) as f64)?;
//! }
//! let tour = Christofides::new().tour(&g)?.expect("a complete graph has a tour");
//! assert_eq!(tour.length(), 5);
//! assert!(tour.weight() <= 1.5 * 8.0);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Dependencies
//!
//! A [`DiGraph::dag`](crate::DiGraph::dag) refuses an edge that would close a cycle, so a build
//! plan that was accepted is always orderable. Any graph can be checked with
//! [`TopologicalOrderIterator`](crate::traverse::TopologicalOrderIterator).
//!
//! ```
//! use jgrapht::*;
//!
//! let mut plan = DiGraph::<&str>::dag();
//! plan.add_edge_with_vertices("compile", "test")?;
//! plan.add_edge_with_vertices("compile", "docs")?;
//! plan.add_edge_with_vertices("test", "package")?;
//! plan.add_edge_with_vertices("docs", "package")?;
//! assert!(plan.add_edge(&"package", &"compile").is_err()); // would be a cycle
//!
//! let order = plan.topological_order().unwrap();
//! assert_eq!(order[0], "compile");
//! assert_eq!(order[3], "package");
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Random graphs
//!
//! Random generators take any [`rand::RngCore`](https://docs.rs/rand); the same seed gives the
//! same graph on every run.
//!
//! ```
//! use jgrapht::alg::connectivity::connected_components;
//! use jgrapht::generate::{BarabasiAlbertGraphGenerator, GnpRandomGraphGenerator, GraphGenerator};
//! use jgrapht::*;
//! use rand::SeedableRng;
//! use rand::rngs::StdRng;
//!
//! let mut gnp = UGraph::<u32>::simple().with_vertex_factory(|i| i as u32);
//! GnpRandomGraphGenerator::new(50, 0.2, StdRng::seed_from_u64(1), false)?.generate_default(&mut gnp)?;
//! assert_eq!(gnp.vertex_count(), 50);
//!
//! let mut scale_free = UGraph::<u32>::simple().with_vertex_factory(|i| i as u32);
//! BarabasiAlbertGraphGenerator::new(3, 2, 100, StdRng::seed_from_u64(1))?.generate_default(&mut scale_free)?;
//! assert_eq!(scale_free.vertex_count(), 100);
//! assert_eq!(connected_components(&scale_free).len(), 1);
//! # Ok::<(), GraphError>(())
//! ```
//!
//! # Maximum flow and minimum cut
//!
//! See [Maximum flow and minimum cut](crate::guide#maximum-flow-and-minimum-cut) in the guide for
//! the capacity model and the algorithms. The minimum cut tells you which edges limit the flow:
//!
//! ```
//! use jgrapht::alg::flow::{EdmondsKarp, MaximumFlowAlgorithm};
//! use jgrapht::*;
//!
//! let mut pipes = DiGraph::<&str>::simple().weighted();
//! pipes.add_vertices(["well", "pump", "tank", "town"]);
//! pipes.add_weighted_edge(&"well", &"pump", 8.0)?;
//! pipes.add_weighted_edge(&"pump", &"tank", 3.0)?; // the bottleneck
//! pipes.add_weighted_edge(&"pump", &"town", 2.0)?;
//! pipes.add_weighted_edge(&"tank", &"town", 5.0)?;
//!
//! let flow = EdmondsKarp::new(&pipes)?.maximum_flow(&"well", &"town")?;
//! assert_eq!(flow.value(), 5.0);
//! assert_eq!(flow.cut_edges().len(), 2);
//! # Ok::<(), GraphError>(())
//! ```
