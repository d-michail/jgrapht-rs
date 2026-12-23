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

//! GML strings and numbers beyond the ported Java cases.

use jgrapht::{DefaultEdge, DiGraph, Graph, GraphMut, GraphMutExt};
use jgrapht_io::gml::{GmlExporter, GmlImporter, GmlParameter, GmlStringSyntax};
use jgrapht_io::{
    Attribute, AttributeMap, AttributeType, GraphExporter, GraphImporter, IoError, Result,
};
use std::cell::RefCell;
use std::rc::Rc;

fn graph() -> DiGraph<i64> {
    DiGraph::<i64>::pseudo().weighted()
}

/// Imports `input` and returns the attributes of all vertices, in order, without `ID`.
fn vertex_attributes_with(
    mut importer: GmlImporter<i64, DefaultEdge>,
    input: &str,
) -> Result<Vec<(i64, String, Attribute)>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    importer.set_vertex_factory(|id| id);
    importer.set_vertex_attribute_consumer(move |v, key, value| {
        if key != "ID" {
            sink.borrow_mut().push((*v, key.to_owned(), value.clone()));
        }
        Ok(())
    });
    importer.import_str(&mut graph(), input)?;
    Ok(seen.take())
}

fn read_value(gml_value: &str) -> Result<Attribute> {
    let input = format!("graph [ node [ id 1 k {gml_value} ] ]");
    let mut all = vertex_attributes_with(GmlImporter::new(), &input)?;
    assert_eq!(all.len(), 1, "{all:?}");
    Ok(all.remove(0).2)
}

fn export_value(value: &str, escape: bool) -> String {
    let mut graph = graph();
    graph.add_vertex(1);
    let mut exporter = GmlExporter::<i64, DefaultEdge>::new();
    exporter.set_parameter(GmlParameter::ExportCustomVertexAttributes, true);
    exporter.set_parameter(GmlParameter::EscapeStringsAsJava, escape);
    let value = value.to_owned();
    exporter.set_vertex_attribute_provider(move |_| {
        AttributeMap::from([("k".to_owned(), Attribute::from(value.clone()))])
    });
    exporter.export_to_string(&graph).unwrap()
}

#[test]
fn reads_non_ascii_strings_as_utf8() {
    assert_eq!(read_value("\"é 日本 😀\"").unwrap().value(), "é 日本 😀");
}

#[test]
fn export_then_import_keeps_quotes_and_backslashes() {
    for value in [
        "a\"b",
        "end\\",
        "\\",
        "\"",
        "\\\"",
        "C:\\new\\dir",
        "a\\\\",
        "&quot;",
        "a\nb\r\tc",
        "é",
    ] {
        for escape in [false, true] {
            let text = export_value(value, escape);
            let read = vertex_attributes_with(GmlImporter::new(), &text)
                .unwrap_or_else(|error| panic!("{value:?}, escape {escape}: {error}\n{text}"));
            assert_eq!(read.len(), 1, "{value:?}, escape {escape}\n{text}");
            assert_eq!(read[0].2.value(), value, "escape {escape}\n{text}");
        }
    }
}

#[test]
fn default_export_leaves_other_values_as_java_writes_them() {
    let text = export_value("é\n\t<&> 'x'", false);
    assert!(text.contains("k \"é\n\t<&> 'x'\"\n"), "{text}");
}

#[test]
fn reads_java_escapes() {
    let read = |text: &str| {
        read_value(&format!("\"{text}\""))
            .unwrap()
            .value()
            .to_owned()
    };
    assert_eq!(
        read(r#"\\ \" \' \n \r \t \b \f"#),
        "\\ \" ' \n \r \t \u{8} \u{c}"
    );
    assert_eq!(read(r"\u00e9 \uuu0041 \uD83D\uDE00 \101 \0"), "é A 😀 A \0");
    // Not a Java escape: kept as written, where Java drops the backslash or throws.
    assert_eq!(
        read(r"\x C:\users \uD83D \uD83D\u0041"),
        r"\x C:\users \uD83D \uD83DA"
    );
}

#[test]
fn reads_signs_and_exponents() {
    for (text, kind, value) in [
        ("1.5E3", AttributeType::Double, 1500.0),
        ("1.5e-3", AttributeType::Double, 0.0015),
        ("-2E+2", AttributeType::Double, -200.0),
        ("+2", AttributeType::Int, 2.0),
        ("+.5", AttributeType::Double, 0.5),
        ("5.", AttributeType::Double, 5.0),
    ] {
        let read = read_value(text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(read.attribute_type(), kind, "{text}");
        assert_eq!(read.value().parse::<f64>().unwrap(), value, "{text}");
    }
    for text in ["-", "+", ".", "+-2", "1.2.3", "1-2", "E3"] {
        assert!(read_value(text).is_err(), "{text}");
    }
}

#[test]
fn entities_are_text_by_default_as_in_java() {
    assert_eq!(
        read_value("\"&quot;x&quot;\"").unwrap().value(),
        "&quot;x&quot;"
    );
}

#[test]
fn the_largest_node_id_does_not_overflow() {
    let input = format!("graph [ node [ id {} k 1 ] ]", i64::MAX);
    assert_eq!(
        vertex_attributes_with(GmlImporter::new(), &input).unwrap()[0].0,
        i64::MAX
    );
    let input = format!("graph [ node [ id {} ] node [ k 1 ] ]", i64::MAX);
    assert!(vertex_attributes_with(GmlImporter::new(), &input).is_err());
}

#[test]
fn entities_are_decoded_on_request() {
    let read = |text: &str| {
        let mut importer = GmlImporter::new();
        importer.set_string_syntax(GmlStringSyntax::Entities);
        let input = format!("graph [ node [ id 1 k \"{text}\" ] ]");
        vertex_attributes_with(importer, &input).unwrap()[0]
            .2
            .value()
            .to_owned()
    };
    assert_eq!(
        read("&quot;x&quot; &amp;lt; &lt;&gt;&apos;"),
        "\"x\" &lt; <>'"
    );
    assert_eq!(
        read("&#233;&#xE9;&eacute;&nbsp;&yuml;&#128512;"),
        "ééé\u{a0}ÿ😀"
    );
    // Unknown or incomplete entities, and backslashes, are text.
    assert_eq!(
        read(r"&nope; & &#; &#xD800; &#-1; &amp C:\new\"),
        r"&nope; & &#; &#xD800; &#-1; &amp C:\new\"
    );
}

#[test]
fn nested_strings_stay_as_written() {
    assert_eq!(
        read_value(r#"[ s "a\"b\n&quot;" x +1 ]"#).unwrap().value(),
        r#"[ s "a\"b\n&quot;" x +1 ]"#
    );
}

#[test]
fn a_key_may_follow_a_number_directly() {
    let read =
        vertex_attributes_with(GmlImporter::new(), "graph [ node [ id 1k 2edges 3 ] ]").unwrap();
    assert_eq!(read[0].2.value(), "2");
    assert_eq!((read[1].1.as_str(), read[1].2.value()), ("edges", "3"));
}

fn export_ids(ids: fn(&i64) -> String) -> Result<String> {
    let mut graph = graph();
    graph.add_vertices([10, -20]);
    graph.add_edge(&10, &-20).unwrap();
    GmlExporter::<i64, DefaultEdge>::with_vertex_id_provider(ids).export_to_string(&graph)
}

#[test]
fn vertex_ids_come_from_the_provider() {
    let text = export_ids(i64::to_string).unwrap();
    assert!(text.contains("source 10\n\t\ttarget -20\n"), "{text}");
    let mut copy = graph();
    let mut importer = GmlImporter::new();
    importer.set_vertex_factory(|id| id);
    importer.import_str(&mut copy, &text).unwrap();
    assert!(copy.contains_vertex(&10) && copy.contains_vertex(&-20));
}

#[test]
fn invalid_and_duplicate_ids_are_export_errors() {
    let providers: [fn(&i64) -> String; 6] = [
        |v| format!("v{v}"),
        |v| format!("{v}.0"),
        |v| format!("{v}00000000000000000000"),
        |_| String::new(),
        |_| "1".into(),
        // The same number, written in two ways.
        |v| if *v > 0 { "7".into() } else { "+07".into() },
    ];
    for provider in providers {
        let result = export_ids(provider);
        assert!(matches!(result, Err(IoError::Export(_))), "{result:?}");
    }
}

#[test]
fn values_that_gml_cannot_express_are_export_errors() {
    let mut graph = graph();
    graph.add_vertex(1);
    let edge = graph.add_edge(&1, &1).unwrap().unwrap();
    let export = |graph: &DiGraph<i64>, name: &'static str, value: Attribute| {
        let mut exporter = GmlExporter::<i64, DefaultEdge>::new();
        exporter.set_export_edge_weights(true);
        exporter.set_parameter(GmlParameter::ExportCustomVertexAttributes, true);
        exporter.set_vertex_attribute_provider(move |_| {
            AttributeMap::from([(name.to_owned(), value.clone())])
        });
        exporter.export_to_string(graph)
    };
    assert!(export(&graph, "k", 1.5.into()).is_ok());
    for (name, value) in [
        ("k", f64::NAN.into()),
        ("k", f64::INFINITY.into()),
        ("two words", 1.into()),
        ("", 1.into()),
    ] {
        let result = export(&graph, name, value);
        assert!(
            matches!(result, Err(IoError::Export(_))),
            "{name}: {result:?}"
        );
    }
    graph.set_edge_weight(&edge, f64::INFINITY).unwrap();
    let result = export(&graph, "k", 1.into());
    assert!(matches!(result, Err(IoError::Export(_))), "{result:?}");

    let mut exporter = GmlExporter::<i64, DefaultEdge>::new();
    exporter.set_edge_id_provider(|_| "e1".into());
    let result = exporter.export_to_string(&graph);
    assert!(matches!(result, Err(IoError::Export(_))), "{result:?}");
}
