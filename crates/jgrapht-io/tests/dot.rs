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

use indexmap::IndexMap;
use jgrapht::{DefaultEdge, DiGraph, Graph, GraphMut, GraphMutExt, UGraph};
use jgrapht_io::dot::{DotExporter, DotImporter, DotSubgraph, is_valid_id, read_header};
use jgrapht_io::{Attribute, AttributeMap, GraphExporter, GraphImporter, IoError};
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn validates_dot_ids() {
    for valid in [
        "abc",
        "_abc123",
        "12.5",
        "-3",
        "\"two words\"",
        "<<b>x</b>>",
    ] {
        assert!(is_valid_id(valid), "{valid}");
    }
    // Graphviz reads the last one as the three identifiers <b>, x and </b>
    for invalid in ["", "two words", "1abc", "a-b", "<b>x</b>"] {
        assert!(!is_valid_id(invalid), "{invalid}");
    }
}

#[test]
fn imports_chained_directed_edges_comments_and_ports() {
    let input = "digraph G { // comment\n a:out -> b -> c [label=\"chain\"]; /* x */ c -> c; }";
    let mut graph = DiGraph::<String>::pseudo();
    let mut importer = DotImporter::new();
    importer.set_vertex_factory(str::to_owned);
    importer.import_str(&mut graph, input).unwrap();
    assert_eq!(graph.vertex_count(), 3);
    assert_eq!(graph.edge_count(), 3);
    assert!(graph.contains_edge_between(&String::from("a"), &String::from("b")));
    assert!(graph.contains_edge_between(&String::from("c"), &String::from("c")));
}

#[test]
fn exporter_matches_basic_java_layout() {
    let mut graph = UGraph::<usize>::simple();
    graph.add_vertex(1);
    graph.add_vertex(2);
    graph.add_edge(&1, &2).unwrap();
    let mut exporter: DotExporter<usize, DefaultEdge> =
        DotExporter::with_vertex_id_provider(|vertex: &usize| vertex.to_string());
    exporter.set_vertex_attribute_provider(|vertex| {
        if *vertex == 1 {
            IndexMap::from([("label".into(), Attribute::from("one"))])
        } else {
            IndexMap::new()
        }
    });
    assert_eq!(
        exporter.export_to_string(&graph).unwrap(),
        "strict graph G {\n  1 [ label=\"one\" ];\n  2;\n  1 -- 2;\n}\n"
    );
}

#[test]
fn rejects_direction_mismatch() {
    let mut graph = UGraph::<String>::simple();
    let mut importer = DotImporter::new();
    importer.set_vertex_factory(str::to_owned);
    assert!(
        importer
            .import_str(&mut graph, "digraph { a -> b }")
            .is_err()
    );
}

/// Exports a vertex whose attribute `label` is `value` and returns the DOT text.
fn export_label(value: &str) -> String {
    let mut graph = UGraph::<i32>::simple();
    graph.add_vertex(1);
    let mut exporter = DotExporter::<i32, DefaultEdge>::new();
    let value = value.to_owned();
    exporter.set_vertex_attribute_provider(move |_| {
        AttributeMap::from([("label".to_owned(), Attribute::from(value.clone()))])
    });
    exporter.export_to_string(&graph).unwrap()
}

fn import_label(text: &str) -> Result<String, IoError> {
    let mut graph = UGraph::<String>::simple();
    let mut importer = DotImporter::new();
    let label = Rc::new(RefCell::new(String::new()));
    let sink = label.clone();
    importer.set_vertex_factory(str::to_owned);
    importer.set_vertex_attribute_consumer(move |_, key, value| {
        if key == "label" {
            *sink.borrow_mut() = value.value().to_owned();
        }
        Ok(())
    });
    importer.import_str(&mut graph, text)?;
    Ok(label.take())
}

#[test]
fn labels_with_backslashes_and_quotes_survive_export_and_import() {
    for value in [
        "end\\",
        "end\\\\",
        "\\",
        "\"",
        "a\"b",
        "a\\\"b",
        "a\\\\\"b",
        "C:\\new\\dir",
        "\\\\srv",
    ] {
        let text = export_label(value);
        let read = import_label(&text).unwrap_or_else(|error| panic!("{value:?}: {error}\n{text}"));
        assert_eq!(read, value, "{text}");
    }
}

#[test]
fn dot_escapes_in_labels_are_written_unchanged() {
    for value in ["one\\ntwo\\l", "\\N", "a\\\\b", "\\G \\r"] {
        let text = export_label(value);
        assert!(text.contains(&format!("label=\"{value}\"")), "{text}");
        assert_eq!(import_label(&text).unwrap(), value);
    }
}

#[test]
fn quoted_keywords_are_identifiers() {
    let mut graph = UGraph::<String>::simple();
    let mut importer = DotImporter::new();
    importer.set_vertex_factory(str::to_owned);
    importer
        .import_str(
            &mut graph,
            "graph { \"node\" [label=x]; \"subgraph\" -- \"edge\" }",
        )
        .unwrap();
    assert!(graph.vertices().eq(["node", "subgraph", "edge"].iter()));
}

#[test]
fn an_assignment_does_not_remove_a_vertex_of_the_same_name() {
    let mut graph = UGraph::<String>::simple();
    let mut importer = DotImporter::new();
    importer.set_vertex_factory(str::to_owned);
    importer
        .import_str(&mut graph, "graph { a -- b; a = c }")
        .unwrap();
    assert_eq!((graph.vertex_count(), graph.edge_count()), (2, 1));
}

#[test]
fn the_header_tells_the_direction_before_the_import() {
    let header = read_header("/* c */ strict DiGraph \"my graph\" {\n a -> \"broken").unwrap();
    assert!(header.directed && header.strict);
    assert_eq!(header.graph_id.as_deref(), Some("my graph"));
    let header = read_header("graph{}").unwrap();
    assert!(!header.directed && !header.strict);
    assert_eq!(header.graph_id, None);
    for input in ["", "digraph", "digraph a b {", "\"graph\" {", "strict {"] {
        assert!(
            matches!(read_header(input), Err(IoError::Import(_))),
            "{input}"
        );
    }
}

#[test]
fn graph_attribute_values_are_quoted_when_needed() {
    let mut graph = UGraph::<i32>::simple();
    graph.add_vertex(1);
    let mut exporter = DotExporter::<i32, DefaultEdge>::new();
    exporter.set_graph_attribute_provider(|| {
        ["LR", "two words", "\"quoted\"", "a\"b\\"]
            .into_iter()
            .enumerate()
            .map(|(i, value)| (format!("k{i}"), Attribute::from(value)))
            .collect()
    });
    let text = exporter.export_to_string(&graph).unwrap();
    assert!(
        text.contains("  k0=LR;\n  k1=\"two words\";\n  k2=\"quoted\";\n  k3=\"a\\\"b\\\\\";\n"),
        "{text}"
    );
}

#[test]
fn quoted_ids_must_end_at_their_last_quote() {
    for id in ["\"a\"", "\"\"", "\"a\\\"b\"", "\"end\\\\\""] {
        assert!(is_valid_id(id), "{id}");
    }
    for id in ["\"a\"b\"", "\"end\\\"", "\""] {
        assert!(!is_valid_id(id), "{id}");
    }
}

#[test]
fn ids_that_are_keywords_are_exported_in_quotes() {
    let ids = [
        "node", "Edge", "GRAPH", "digraph", "subgraph", "strict", "nodes",
    ];
    let mut graph = DiGraph::<String>::simple();
    graph.add_vertices(ids.map(String::from));
    graph.add_edge(&"node".into(), &"nodes".into()).unwrap();
    let mut exporter = DotExporter::<String, DefaultEdge>::with_vertex_id_provider(String::clone);
    exporter.set_graph_id_provider(|| "graph".into());
    exporter.set_graph_attribute_provider(|| {
        AttributeMap::from([("k".to_owned(), Attribute::from("edge"))])
    });
    exporter.set_vertex_attribute_provider(|v| {
        AttributeMap::from([("label".to_owned(), Attribute::from(v.as_str()))])
    });
    exporter.set_subgraph_provider(|| {
        IndexMap::from([(
            "node".to_owned(),
            DotSubgraph::new(["strict".to_owned()], []),
        )])
    });
    let text = exporter.export_to_string(&graph).unwrap();
    for part in [
        "strict digraph \"graph\" {\n",
        "  k=\"edge\";\n",
        "  \"Edge\" [ label=\"Edge\" ];\n",
        "  nodes [ label=\"nodes\" ];\n",
        "  \"node\" -> nodes;\n",
        "  subgraph \"node\" {\n    \"strict\";\n",
    ] {
        assert!(text.contains(part), "{part:?} not in\n{text}");
    }

    let mut copy = DiGraph::<String>::simple();
    let mut importer = DotImporter::new();
    importer.set_vertex_with_attributes_factory(|id, attributes| {
        assert_eq!(attributes["label"].value(), id);
        id.to_owned()
    });
    importer.import_str(&mut copy, &text).unwrap();
    assert!(copy.vertices().eq(ids.iter()));
    assert_eq!(copy.edge_count(), 1);
}
