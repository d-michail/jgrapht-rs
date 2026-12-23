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

use jgrapht::{DefaultEdge, DiGraph, Graph, GraphMut, GraphMutExt};
use jgrapht_io::graphml::{AttributeCategory, GraphMlExporter, GraphMlImporter};
use jgrapht_io::{Attribute, AttributeMap, AttributeType, GraphExporter, GraphImporter};

#[test]
fn imports_typed_keys_defaults_and_weights() {
    let input = r#"<?xml version="1.0"?>
    <graphml xmlns="http://graphml.graphdrawing.org/xmlns">
      <key id="label" for="node" attr.name="label" attr.type="string"><default>unknown</default></key>
      <key id="w" for="edge" attr.name="cost" attr.type="double"><default>1.5</default></key>
      <graph id="G" edgedefault="directed">
        <node id="a"><data key="label">Alpha</data></node>
        <node id="b"/>
        <edge source="a" target="b"><data key="w">2.5</data></edge>
      </graph>
    </graphml>"#;
    let mut graph = DiGraph::<String>::multi().weighted();
    let mut importer = GraphMlImporter::new();
    importer.set_vertex_factory(str::to_owned);
    importer.set_edge_weight_attribute_name("cost");
    importer.import_str(&mut graph, input).unwrap();
    assert_eq!(graph.vertex_count(), 2);
    let a = String::from("a");
    let b = String::from("b");
    assert_eq!(
        graph.edge_weight(graph.edge_between(&a, &b).unwrap()),
        Some(2.5)
    );
}

#[test]
fn exports_and_reimports_graphml() {
    let mut graph = DiGraph::<usize>::simple().weighted();
    graph.add_vertices([1, 2]);
    let edge = graph.add_edge(&1, &2).unwrap().unwrap();
    graph.set_edge_weight(&edge, 3.0).unwrap();
    let mut exporter: GraphMlExporter<usize, DefaultEdge> = GraphMlExporter::new();
    exporter.set_export_edge_weights(true);
    let xml = exporter.export_to_string(&graph).unwrap();
    assert!(xml.contains("edgedefault=\"directed\""));
    assert!(xml.contains(">3.0</data>"));

    let mut copy = DiGraph::<usize>::simple().weighted();
    let mut importer = GraphMlImporter::new();
    importer.set_vertex_factory(|id| id.parse().unwrap());
    importer.import_str(&mut copy, &xml).unwrap();
    assert_eq!(copy.edge_count(), 1);
    assert_eq!(copy.edge_weight(copy.edges().next().unwrap()), Some(3.0));
}

#[test]
fn text_keeps_entities_cdata_and_whitespace() {
    let mut graph = DiGraph::<String>::simple();
    let mut importer = GraphMlImporter::<String, DefaultEdge>::new();
    importer.set_vertex_factory(str::to_owned);
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    importer.set_vertex_attribute_consumer(move |_, key, value| {
        sink.borrow_mut()
            .push((key.to_owned(), value.value().to_owned()));
        Ok(())
    });
    importer
        .import_str(
            &mut graph,
            "<graphml><key id=\"k\" for=\"node\" attr.name=\"s\" attr.type=\"string\"/>\
             <key id=\"n\" for=\"node\" attr.name=\"n\" attr.type=\"int\"/>\
             <graph edgedefault=\"directed\"><node id=\"1\">\
             <data key=\"k\"> a&amp;b &#233;&lt; <![CDATA[c<d]]>\n</data>\
             <data key=\"n\">\n 7 </data></node></graph></graphml>",
        )
        .unwrap();
    let seen = seen.borrow();
    assert_eq!(seen[1], ("s".to_owned(), " a&b é< c<d\n".to_owned()));
    assert_eq!(seen[2], ("n".to_owned(), "7".to_owned()));
}

/// An exporter whose graph, vertices and edges all have an attribute `note`.
fn note_exporter() -> GraphMlExporter<i32, DefaultEdge> {
    let note = |value: &str| AttributeMap::from_iter([("note".to_owned(), Attribute::from(value))]);
    let mut exporter = GraphMlExporter::new();
    exporter.set_graph_attribute_provider(move || note("G"));
    exporter.set_vertex_attribute_provider(move |_| note("V"));
    exporter.set_edge_attribute_provider(move |_| note("E"));
    exporter
}

/// The values of `note` that reach the graph, the two vertices and the edge of an exported file.
fn exported_notes(exporter: &mut GraphMlExporter<i32, DefaultEdge>) -> String {
    let mut graph = DiGraph::<i32>::simple();
    graph.add_vertex(1);
    graph.add_vertex(2);
    graph.add_edge(&1, &2).unwrap();
    let text = exporter.export_to_string(&graph).unwrap();

    let notes = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let mut importer = GraphMlImporter::<String, DefaultEdge>::new();
    importer.set_vertex_factory(str::to_owned);
    let sink = notes.clone();
    let record = move |key: &str, value: &Attribute| {
        if key == "note" {
            sink.borrow_mut().push_str(value.value());
        }
        Ok(())
    };
    importer.set_graph_attribute_consumer(record.clone());
    let vertex = record.clone();
    importer.set_vertex_attribute_consumer(move |_, key, value| vertex(key, value));
    importer.set_edge_attribute_consumer(move |_, key, value| record(key, value));
    importer
        .import_str(&mut DiGraph::<String>::simple(), &text)
        .unwrap();
    notes.take()
}

fn register(
    exporter: &mut GraphMlExporter<i32, DefaultEdge>,
    category: AttributeCategory,
    default: Option<&str>,
) {
    exporter
        .register_attribute(
            "note",
            category,
            AttributeType::String,
            default.map(str::to_owned),
        )
        .unwrap();
}

#[test]
fn components_can_have_attributes_with_the_same_name() {
    use AttributeCategory::{All, Edge, Graph, Node};
    for (categories, expected) in [
        (&[Node, Edge][..], "VVE"),
        (&[Edge, Node], "VVE"),
        (&[Graph, Node, Edge], "GVVE"),
        (&[Node, Node], "VV"),
        (&[Node, All], "GVVE"),
        (&[All, Node], "GVVE"),
        (&[All, Edge, Graph], "GVVE"),
    ] {
        let mut exporter = note_exporter();
        for &category in categories {
            register(&mut exporter, category, None);
        }
        assert_eq!(exported_notes(&mut exporter), expected, "{categories:?}");
    }
}

#[test]
fn a_specific_attribute_overrides_the_default_of_a_general_one() {
    // "V" is the default of the vertices only, "E" the default of everything else.
    let mut exporter = note_exporter();
    register(&mut exporter, AttributeCategory::All, Some("E"));
    register(&mut exporter, AttributeCategory::Node, Some("V"));
    let mut graph = DiGraph::<i32>::simple();
    graph.add_vertex(1);
    let text = exporter.export_to_string(&graph).unwrap();
    let keys: Vec<_> = text.lines().filter(|line| line.contains("<key")).collect();
    assert_eq!(keys.len(), 3, "{text}");
    for (category, default) in [("node", "V"), ("graph", "E"), ("edge", "E")] {
        assert!(
            keys.iter()
                .any(|key| key.contains(&format!("for=\"{category}\""))
                    && key.contains(&format!("<default>{default}<"))),
            "{text}"
        );
    }
    assert!(exported_notes(&mut exporter).contains("VVE"));
}

#[test]
fn unregistering_removes_the_attribute_of_every_component() {
    let mut exporter = note_exporter();
    register(&mut exporter, AttributeCategory::Node, None);
    register(&mut exporter, AttributeCategory::Edge, None);
    assert!(exporter.set_edge_label_attribute_name("note").is_err());
    exporter.unregister_attribute("note").unwrap();
    assert_eq!(exported_notes(&mut exporter), "");
    exporter.set_edge_label_attribute_name("note").unwrap();
}
