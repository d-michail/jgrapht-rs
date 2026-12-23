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
//! The importers of formats with attributes share one set of factories and consumers.

use jgrapht::{DiGraph, Graph, GraphType};
use jgrapht_io::dot::DotImporter;
use jgrapht_io::gexf::GexfImporter;
use jgrapht_io::gml::GmlImporter;
use jgrapht_io::graphml::GraphMlImporter;
use jgrapht_io::json::JsonImporter;
use jgrapht_io::{Attribute, GraphImporter, IoError};
use std::cell::RefCell;
use std::rc::Rc;

const GML: &str = r#"graph [ g "top" node [ id 1 k "one" ] node [ id 2 k "two" ]
    edge [ source 1 target 2 k "edge" ] ]"#;
const DOT: &str = "digraph { g=top; 1 [k=one]; 2 [k=two]; 1 -> 2 [k=edge] }";
const JSON: &str = r#"{"g":"top","nodes":[{"id":"1","k":"one"},{"id":2,"k":"two"}],
    "edges":[{"id":"e","source":"1","target":"2","k":"edge"}]}"#;
const GRAPHML: &str = r#"<graphml><key id="g" for="graph"/><key id="k" for="all"/><graph>
    <data key="g">top</data><node id="1"><data key="k">one</data></node>
    <node id="2"><data key="k">two</data></node>
    <edge id="e" source="1" target="2"><data key="k">edge</data></edge></graph></graphml>"#;
/// The edge comes first, so its endpoints are created before their nodes are read.
const GEXF: &str = r#"<gexf><graph mode="static">
    <attributes class="node"><attribute id="0" title="k" type="string"/></attributes>
    <attributes class="edge"><attribute id="0" title="k" type="string"/></attributes>
    <edges><edge id="e" source="1" target="2" label="named">
      <attvalues><attvalue for="0" value="edge"/></attvalues></edge></edges>
    <nodes><node id="1"><attvalues><attvalue for="0" value="one"/></attvalues></node>
    <node id="2"><attvalues><attvalue for="0" value="two"/></attvalues></node></nodes>
    </graph></gexf>"#;

type Log = Rc<RefCell<Vec<(String, String, String)>>>;

fn graph() -> DiGraph<String, String> {
    DiGraph::without_edge_factory(GraphType::pseudograph().directed(true))
}

fn record(log: &Log, element: &str, name: &str, value: &Attribute) {
    log.borrow_mut()
        .push((element.into(), name.into(), value.value().into()));
}

/// Tests one importer; `$graph` is the name and value of its graph attribute.
macro_rules! importer_tests {
    ($name:ident, $importer:ident, $input:expr, $graph:expr) => {
        mod $name {
            use super::*;

            #[test]
            fn factories_and_consumers_receive_attributes() {
                let log = Log::default();
                let mut importer = $importer::<String, String>::new();
                importer.set_vertex_with_attributes_factory(|id, attributes| {
                    format!("{id}-{}", attributes["k"])
                });
                importer.set_edge_with_attributes_factory(|attributes| attributes["k"].to_string());
                let sink = log.clone();
                importer.set_graph_attribute_consumer(move |name, value| {
                    record(&sink, "graph", name, value);
                    Ok(())
                });
                let sink = log.clone();
                importer.set_vertex_attribute_consumer(move |vertex, name, value| {
                    record(&sink, vertex, name, value);
                    Ok(())
                });
                let sink = log.clone();
                importer.set_edge_attribute_consumer(move |edge, name, value| {
                    record(&sink, edge, name, value);
                    Ok(())
                });
                let mut graph = graph();
                importer.import_str(&mut graph, $input).unwrap();
                assert_eq!(graph.vertex_count(), 2);
                assert_eq!(graph.edge_source(&"edge".into()).unwrap(), "1-one");
                assert_eq!(graph.edge_target(&"edge".into()).unwrap(), "2-two");
                let log = log.borrow();
                let (name, value) = $graph;
                for (element, name, value) in [
                    ("graph", name, value),
                    ("1-one", "ID", "1"),
                    ("1-one", "k", "one"),
                    ("2-two", "ID", "2"),
                    ("2-two", "k", "two"),
                    ("edge", "k", "edge"),
                ] {
                    let entry = (element.into(), name.into(), value.into());
                    assert!(log.contains(&entry), "{entry:?} not in {log:?}");
                }
            }

            #[test]
            fn failing_factories_stop_the_import() {
                let mut importer = $importer::<String, String>::new();
                importer.try_set_vertex_with_attributes_factory(|id, attributes| {
                    if attributes["k"].value() == "two" {
                        return Err("two is not allowed".into());
                    }
                    Ok(id.to_string())
                });
                let error = importer.import_str(&mut graph(), $input).unwrap_err();
                assert!(
                    matches!(&error, IoError::Callback(source)
                        if source.to_string() == "two is not allowed"),
                    "{error:?}"
                );

                let mut importer = $importer::<String, String>::new();
                importer.set_vertex_with_attributes_factory(|id, _| id.to_string());
                importer.try_set_edge_with_attributes_factory(|attributes| {
                    Ok(attributes["k"].value().parse::<i32>()?.to_string())
                });
                let error = importer.import_str(&mut graph(), $input).unwrap_err();
                assert!(
                    matches!(&error, IoError::Callback(source)
                        if source.is::<std::num::ParseIntError>()),
                    "{error:?}"
                );
            }

            #[test]
            fn consumer_errors_stop_the_import() {
                let mut importer = $importer::<String, String>::new();
                importer.set_graph_attribute_consumer(|_, _| Err(IoError::Import("stop".into())));
                let mut graph = graph();
                let result = importer.import_str(&mut graph, $input);
                assert!(matches!(result, Err(IoError::Import(text)) if text == "stop"));
                assert_eq!(graph.vertex_count(), 0);
            }
        }
    };
}

importer_tests!(gml, GmlImporter, GML, ("g", "top"));
importer_tests!(dot, DotImporter, DOT, ("g", "top"));
importer_tests!(json, JsonImporter, JSON, ("g", "top"));
importer_tests!(graphml, GraphMlImporter, GRAPHML, ("g", "top"));
importer_tests!(gexf, GexfImporter, GEXF, ("mode", "static"));

/// Collects what the edge consumer receives.
macro_rules! edge_attributes {
    ($importer:ident, $input:expr) => {{
        let log = Log::default();
        let mut importer = $importer::<String, String>::new();
        importer.set_vertex_factory(|id| id.to_string());
        importer.set_edge_with_attributes_factory(|_| "e".into());
        let sink = log.clone();
        importer.set_edge_attribute_consumer(move |edge, name, value| {
            record(&sink, edge, name, value);
            Ok(())
        });
        importer.import_str(&mut graph(), $input).unwrap();
        let log = log.borrow();
        log.iter()
            .map(|(_, name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
    }};
}

#[test]
fn edge_identifiers_and_gexf_labels_are_reported() {
    assert_eq!(edge_attributes!(JsonImporter, JSON), ["ID=e", "k=edge"]);
    assert_eq!(
        edge_attributes!(GraphMlImporter, GRAPHML),
        ["ID=e", "k=edge"]
    );
    assert_eq!(
        edge_attributes!(GexfImporter, GEXF),
        ["ID=e", "source=1", "target=2", "label=named", "k=edge"]
    );
}

#[test]
fn gml_vertices_that_only_edges_mention_have_an_id_and_no_attributes() {
    let log = Log::default();
    let mut importer = GmlImporter::<String, String>::new();
    importer.set_vertex_with_attributes_factory(|id, attributes| {
        assert!(attributes.is_empty());
        id.to_string()
    });
    importer.set_edge_with_attributes_factory(|_| "e".into());
    let sink = log.clone();
    importer.set_vertex_attribute_consumer(move |vertex, name, value| {
        record(&sink, vertex, name, value);
        Ok(())
    });
    importer
        .import_str(&mut graph(), "graph [ edge [ source 7 target 7 ] ]")
        .unwrap();
    assert_eq!(*log.borrow(), [("7".into(), "ID".into(), "7".into())]);
}
