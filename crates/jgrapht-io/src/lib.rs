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

#![deny(missing_docs)]
//! Graph import and export.
//!
//! Every format lives in its own module. Importers implement [`GraphImporter`] (read into a graph that
//! you create) and exporters implement [`GraphExporter`]; both report malformed input and failed
//! writes as [`IoError`] and never panic on bad input.
//!
//! | Format | Module | Import | Export |
//! |---|---|---|---|
//! | DIMACS (shortest path, max clique, colouring) | [`dimacs`] | yes | yes |
//! | CSV (edge list, adjacency list, matrix) | [`csv`] | yes | yes |
//! | graph6, sparse6, digraph6 | [`graph6`] | yes | yes |
//! | JSON | [`json`] | yes | yes |
//! | GML | [`gml`] | yes | yes |
//! | DOT (Graphviz) | [`dot`] | yes | yes |
//! | GraphML | [`graphml`] | yes | yes |
//! | GEXF | [`gexf`] | yes | yes |
//! | Lemon | [`lemon`] | yes | yes |
//! | Matrix (adjacency and Laplacians) | [`matrix`] | no | yes |
//! | TSPLIB | [`tsplib`] | yes | no |
//!
//! Importers create vertices through the graph's vertex factory or a factory you install, and add edges
//! to the graph you pass in; an error can leave the vertices and edges read so far in the graph.
//! Exporters take identifiers from a vertex-id provider (the default numbers the vertices) and
//! optional attribute providers.
//!
//! ```
//! use jgrapht::{DiGraph, Graph};
//! use jgrapht_io::dimacs::{DimacsExporter, DimacsFormat, DimacsImporter};
//! use jgrapht_io::{GraphExporter, GraphImporter, Result};
//!
//! let mut graph = DiGraph::<usize>::multi()
//!     .weighted()
//!     .with_vertex_factory(|id| id as usize);
//! DimacsImporter::new().import_str(&mut graph, "p sp 3 2\na 1 2 1.5\na 2 3 2.5\n")?;
//! assert_eq!((graph.vertex_count(), graph.edge_count()), (3, 2));
//!
//! let mut exporter = DimacsExporter::with_vertex_id_provider(|v: &usize| (v + 1).to_string());
//! exporter.set_format(DimacsFormat::ShortestPath);
//! let text = exporter.export_to_string(&graph)?;
//! assert!(text.contains("p sp 3 2"), "{text}");
//! # Ok::<(), jgrapht_io::IoError>(())
//! ```
//!
//! # Choosing a format
//!
//! | You want | Use |
//! |---|---|
//! | to exchange graphs with spreadsheets and scripts | [`csv`] (edge list), [`json`] |
//! | to draw a graph with Graphviz | [`dot`] export |
//! | to exchange attributed graphs with Gephi, yEd, NetworkX | [`graphml`], [`gexf`] |
//! | the smallest text for small unlabelled graphs | [`graph6`] |
//! | benchmark instances | [`dimacs`], [`tsplib`] |
//! | a matrix for numeric tools | [`matrix`] export |
//!
//! # Reading a graph
//!
//! An importer adds what it reads to a graph that you created, so you decide the graph type
//! (directed, weighted, loops allowed, ...) and the vertex type. The importer must know how to turn
//! a vertex *name* from the file into your vertex value: either the graph's vertex factory
//! (which receives a running number) or a factory you install with `set_vertex_factory`.
//!
//! ```
//! use jgrapht::{Graph, UGraph};
//! use jgrapht_io::csv::{CsvFormat, CsvImporter, CsvParameter};
//! use jgrapht_io::{GraphImporter, Result};
//!
//! let text = "Athens,Patras,215\nAthens,Volos,330\nVolos,Larissa,60\n";
//!
//! let mut roads = UGraph::<String>::simple().weighted();
//! let mut importer = CsvImporter::new(CsvFormat::EdgeList);
//! importer.set_parameter(CsvParameter::EdgeWeights, true);
//! importer.set_vertex_factory(|name| name.to_string());
//! importer.import_str(&mut roads, text)?;
//!
//! assert_eq!(roads.vertex_count(), 4);
//! let road = *roads.edge_between(&"Volos".to_string(), &"Larissa".to_string()).unwrap();
//! assert_eq!(roads.edge_weight(&road), Some(60.0));
//! # Ok::<(), jgrapht_io::IoError>(())
//! ```
//!
//! To read a file, pass anything that implements [`std::io::Read`] to `import_graph`:
//!
//! ```no_run
//! use jgrapht::DiGraph;
//! use jgrapht_io::graphml::GraphMlImporter;
//! use jgrapht_io::{GraphImporter, Result};
//! use std::{fs::File, io::BufReader};
//!
//! fn main() -> Result<()> {
//!     let mut graph = DiGraph::<String>::simple();
//!     let mut importer = GraphMlImporter::new();
//!     importer.set_vertex_factory(|id| id.to_string());
//!     importer.import_graph(&mut graph, BufReader::new(File::open("network.graphml")?))?;
//!     Ok(())
//! }
//! ```
//!
//! The importers of formats with attributes ([`gml`], [`dot`], [`json`], [`graphml`], [`gexf`]) share
//! one set of callbacks: factories that build a vertex or an edge from its attributes, fallible
//! `try_set_` variants of them that can reject an attribute, and consumers that receive the
//! attributes of the graph, the vertices and the edges.
//!
//! A malformed document is an [`IoError::Import`] and never a panic. The messages of the GML, DOT and
//! JSON importers start with the line and column of the syntax error, and these importers reject
//! input nested deeper than [`MAX_NESTING_DEPTH`]. An importer adds elements as
//! it reads, so after an error the graph can hold the part read so far; import into a fresh graph
//! if you need all-or-nothing behaviour.
//!
//! # Writing a graph
//!
//! An exporter turns each vertex into a string identifier. The default numbers the vertices; pass
//! your own provider to use names. Attribute providers add labels, colours and other attributes
//! to vertices and edges. This example writes a Graphviz file with labelled edges:
//!
//! ```
//! use jgrapht::{GraphMutExt, UGraph};
//! use jgrapht_io::dot::DotExporter;
//! use jgrapht_io::{Attribute, AttributeMap, AttributeType, GraphExporter, Result};
//!
//! let mut roads = UGraph::<&str>::simple().weighted();
//! roads.add_vertices(["Athens", "Volos"]);
//! let road = roads.add_weighted_edge(&"Athens", &"Volos", 330.0)?.unwrap();
//!
//! let mut exporter = DotExporter::with_vertex_id_provider(|v: &&str| v.to_string());
//! exporter.set_edge_attribute_provider(move |_| {
//!     let mut attributes = AttributeMap::new();
//!     attributes.insert("label".into(), Attribute::new("330 km", AttributeType::String));
//!     attributes
//! });
//! let dot = exporter.export_to_string(&roads)?;
//! assert!(dot.contains("Athens -- Volos"), "{dot}");
//! assert!(dot.contains("330 km"), "{dot}");
//! # let _ = road;
//! # Ok::<(), jgrapht_io::IoError>(())
//! ```
//!
//! Pipe the text to Graphviz (`dot -Tsvg roads.dot > roads.svg`) to draw it. Exporters fail with
//! [`IoError::Export`] when the graph cannot be represented in the format (for example a directed
//! graph in a format for undirected graphs) and with [`IoError::Io`] when the output stream fails.
//!
//! # Streaming without a graph
//!
//! The event-driven importers (for example [`csv::CsvEventDrivenImporter`]) do not build a graph:
//! they report each vertex and edge to a callback as it is read. Use them to count, filter or
//! load into your own structure without the intermediate graph.
//!
//! # Errors
//!
//! Everything returns [`Result`]. [`IoError`] has a variant for each kind of failure (`Io`,
//! `Graph`, `Import`, `Export`, `Callback`), so you can distinguish a missing file from a corrupt
//! one. Failed graph operations keep their [`GraphError`](jgrapht::GraphError) as the source.

#![forbid(unsafe_code)]

mod attribute;
mod callbacks;
pub mod csv;
pub mod dimacs;
pub mod dot;
mod error;
mod event;
mod exporter;
pub mod gexf;
pub mod gml;
pub mod graph6;
pub mod graphml;
pub mod json;
pub mod lemon;
pub mod matrix;
mod parsing;
mod traits;
pub mod tsplib;
mod xml;

pub use attribute::{Attribute, AttributeMap, AttributeType, DefaultAttribute};
pub use error::{CallbackError, IoError, Result};
pub use event::ImportEvent;
pub use exporter::{BaseExporter, IntegerIdProvider};
pub use parsing::MAX_NESTING_DEPTH;
pub use traits::{EventDrivenImporter, GraphExporter, GraphImporter};
