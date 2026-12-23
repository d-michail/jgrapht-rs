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
use jgrapht_io::graphml::{GraphMlExporter, GraphMlImporter};
use jgrapht_io::{GraphExporter, GraphImporter};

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
