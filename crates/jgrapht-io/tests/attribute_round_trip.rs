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
//! Exporting a graph and importing the result keeps identifiers and attribute values, for every
//! format with attributes and for random values made of the characters the formats treat specially.
//!
//! The importers are driven through one macro, so this also checks that they share one API.

use jgrapht::{DefaultEdge, DiGraph, Graph, GraphMut};
use jgrapht_io::dot::{DotExporter, DotImporter, quote_id};
use jgrapht_io::gexf::{GexfAttributeCategory, GexfAttributeType, GexfExporter, GexfImporter};
use jgrapht_io::gml::{GmlExporter, GmlImporter, GmlParameter};
use jgrapht_io::graphml::{AttributeCategory, GraphMlExporter, GraphMlImporter};
use jgrapht_io::json::{JsonExporter, JsonImporter};
use jgrapht_io::{Attribute, AttributeMap, AttributeType, GraphExporter, GraphImporter, Result};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const CASES: u64 = 300;
const KEYS: [&str; 2] = ["k", "second"];

const PIECES: &[&str] = &[
    "\"",
    "\\",
    "\n",
    "\r",
    "\t",
    "\r\n",
    " ",
    "&",
    "<",
    ">",
    "'",
    ";",
    ",",
    "=",
    "[",
    "]",
    "{",
    "}",
    "#",
    "//",
    "/*",
    "*/",
    "--",
    "->",
    "]]>",
    "<![CDATA[",
    "&amp;",
    "&quot;",
    "&#10;",
    "\\n",
    "\\l",
    "\\\"",
    "\\\\",
    "\\u0041",
    "\\101",
    "é",
    "ß",
    "日本",
    "😀",
    "\u{a0}",
    "\u{85}",
    "a",
    "Z",
    "0",
    "-1.5",
    "node",
    "graph",
];

/// The attribute values of one element, by name.
type Values = HashMap<String, String>;

#[derive(Debug, Clone, PartialEq)]
struct Sample<V> {
    vertices: Vec<(V, Values)>,
    /// Source, target, weight and attributes.
    edges: Vec<(V, V, f64, Values)>,
}

fn text(random: &mut StdRng) -> String {
    (0..random.random_range(0..6))
        .map(|_| PIECES[random.random_range(0..PIECES.len())])
        .collect()
}

fn values(random: &mut StdRng) -> Values {
    KEYS.iter()
        .map(|key| ((*key).to_owned(), text(random)))
        .collect()
}

fn sample<V: Clone + PartialEq>(
    random: &mut StdRng,
    mut id: impl FnMut(&mut StdRng) -> V,
) -> Sample<V> {
    let mut vertices: Vec<(V, Values)> = Vec::new();
    while vertices.len() < 4 {
        let vertex = id(random);
        if vertices.iter().all(|(other, _)| *other != vertex) {
            vertices.push((vertex, values(random)));
        }
    }
    let edges = (0..3)
        .map(|_| {
            let mut end = || vertices[random.random_range(0..vertices.len())].0.clone();
            let (source, target) = (end(), end());
            let weight = f64::from(random.random_range(-8..8)) / 4.0;
            (source, target, weight, values(random))
        })
        .collect();
    Sample { vertices, edges }
}

fn string_sample(random: &mut StdRng) -> Sample<String> {
    sample(random, |random| {
        loop {
            let id = text(random);
            if !id.is_empty() {
                return id;
            }
        }
    })
}

fn build<V: Clone + Eq + std::hash::Hash>(sample: &Sample<V>) -> DiGraph<V> {
    let mut graph = DiGraph::<V>::pseudo().weighted();
    for (vertex, _) in &sample.vertices {
        assert!(graph.add_vertex(vertex.clone()));
    }
    for (source, target, weight, _) in &sample.edges {
        let edge = graph.add_edge(source, target).unwrap().unwrap();
        graph.set_edge_weight(&edge, *weight).unwrap();
    }
    graph
}

fn attribute_map(values: &Values) -> AttributeMap {
    KEYS.iter()
        .map(|key| ((*key).to_owned(), Attribute::from(values[*key].as_str())))
        .collect()
}

/// The two attribute providers of `sample`.
macro_rules! provide {
    ($exporter:expr, $sample:expr, $graph:expr) => {{
        let vertices: HashMap<_, _> = $sample.vertices.iter().cloned().collect();
        $exporter.set_vertex_attribute_provider(move |v| attribute_map(&vertices[v]));
        let edges: HashMap<_, _> = $graph
            .edges()
            .copied()
            .zip($sample.edges.iter().map(|edge| edge.3.clone()))
            .collect();
        $exporter.set_edge_attribute_provider(move |e| attribute_map(&edges[e]));
    }};
}

/// Imports `text` and returns what the vertex factory and the edge consumer received.
macro_rules! import {
    ($importer:expr, $text:expr, $convert:expr) => {{
        let mut importer = $importer;
        let vertices = Rc::new(RefCell::new(Vec::new()));
        let sink = vertices.clone();
        importer.set_vertex_with_attributes_factory(move |id, attributes| {
            let vertex = $convert(id);
            sink.borrow_mut().push((vertex, kept(attributes)));
            $convert(id)
        });
        let edges = Rc::new(RefCell::new(HashMap::<DefaultEdge, Values>::new()));
        let sink = edges.clone();
        importer.set_edge_attribute_consumer(move |edge, name, value| {
            if KEYS.contains(&name) {
                sink.borrow_mut()
                    .entry(*edge)
                    .or_default()
                    .insert(name.to_owned(), value.value().to_owned());
            }
            Ok(())
        });
        let mut graph = DiGraph::pseudo().weighted();
        importer.import_str(&mut graph, $text).map(|()| Sample {
            vertices: vertices.take(),
            edges: graph
                .edges()
                .map(|e| {
                    (
                        graph.edge_source(e).unwrap().clone(),
                        graph.edge_target(e).unwrap().clone(),
                        graph.edge_weight(e).unwrap(),
                        edges.borrow().get(e).cloned().unwrap_or_default(),
                    )
                })
                .collect(),
        })
    }};
}

fn kept(attributes: &AttributeMap) -> Values {
    attributes
        .iter()
        .filter(|(name, _)| KEYS.contains(&name.as_str()))
        .map(|(name, value)| (name.clone(), value.value().to_owned()))
        .collect()
}

fn export_gml(sample: &Sample<i64>, escape: bool) -> String {
    let graph = build(sample);
    let mut exporter = GmlExporter::with_vertex_id_provider(|v: &i64| v.to_string());
    exporter.set_parameter(GmlParameter::ExportCustomVertexAttributes, true);
    exporter.set_parameter(GmlParameter::ExportCustomEdgeAttributes, true);
    exporter.set_parameter(GmlParameter::ExportEdgeWeights, true);
    exporter.set_parameter(GmlParameter::EscapeStringsAsJava, escape);
    provide!(exporter, sample, graph);
    exporter.export_to_string(&graph).unwrap()
}

fn import_gml(text: &str) -> Result<Sample<i64>> {
    import!(GmlImporter::new(), text, |id: i64| id)
}

/// DOT has no weights, so the weights of the result are all 1.
fn export_dot(sample: &Sample<String>) -> String {
    let graph = build(sample);
    let mut exporter = DotExporter::with_vertex_id_provider(|v: &String| quote_id(v));
    provide!(exporter, sample, graph);
    exporter.export_to_string(&graph).unwrap()
}

fn import_dot(text: &str) -> Result<Sample<String>> {
    import!(DotImporter::new(), text, str::to_owned)
}

fn export_json(sample: &Sample<String>) -> String {
    let graph = build(sample);
    let mut exporter = JsonExporter::with_vertex_id_provider(String::clone);
    provide!(exporter, sample, graph);
    // JSON writes the weight only as an attribute.
    let edges: HashMap<_, _> = graph
        .edges()
        .copied()
        .zip(sample.edges.iter().cloned())
        .collect();
    exporter.set_edge_attribute_provider(move |e: &DefaultEdge| {
        let (_, _, weight, values) = &edges[e];
        let mut attributes = attribute_map(values);
        attributes.insert("weight".into(), Attribute::from(*weight));
        attributes
    });
    exporter.export_to_string(&graph).unwrap()
}

fn import_json(text: &str) -> Result<Sample<String>> {
    import!(JsonImporter::new(), text, str::to_owned)
}

fn export_graphml(sample: &Sample<String>) -> String {
    let graph = build(sample);
    let mut exporter = GraphMlExporter::with_vertex_id_provider(String::clone);
    exporter.set_export_edge_weights(true);
    for key in KEYS {
        for category in [AttributeCategory::Node, AttributeCategory::Edge] {
            exporter
                .register_attribute(key, category, AttributeType::String, None)
                .unwrap();
        }
    }
    provide!(exporter, sample, graph);
    exporter.export_to_string(&graph).unwrap()
}

fn import_graphml(text: &str) -> Result<Sample<String>> {
    import!(GraphMlImporter::new(), text, str::to_owned)
}

fn export_gexf(sample: &Sample<String>) -> String {
    let graph = build(sample);
    let mut exporter = GexfExporter::new();
    exporter.set_vertex_id_provider(String::clone);
    exporter.set_export_edge_weights(true);
    for key in KEYS {
        for category in [GexfAttributeCategory::Node, GexfAttributeCategory::Edge] {
            exporter
                .register_attribute(key, category, GexfAttributeType::String, None, None)
                .unwrap();
        }
    }
    provide!(exporter, sample, graph);
    exporter.export_to_string(&graph).unwrap()
}

fn import_gexf(text: &str) -> Result<Sample<String>> {
    import!(GexfImporter::new(), text, str::to_owned)
}

fn check<V: PartialEq + std::fmt::Debug>(
    seed: u64,
    sample: &Sample<V>,
    text: &str,
    read: Result<Sample<V>>,
) {
    let read = read.unwrap_or_else(|error| panic!("seed {seed}: {error}\n{text}"));
    assert_eq!(&read, sample, "seed {seed}\n{text}");
}

#[test]
fn gml_keeps_ids_and_values() {
    for seed in 0..CASES {
        let mut random = StdRng::seed_from_u64(seed);
        let sample = sample(&mut random, |random| random.random::<i64>());
        for escape in [false, true] {
            let text = export_gml(&sample, escape);
            check(seed, &sample, &text, import_gml(&text));
        }
    }
}

#[test]
fn dot_keeps_ids_and_values() {
    for seed in 0..CASES {
        let mut sample = string_sample(&mut StdRng::seed_from_u64(seed));
        let text = export_dot(&sample);
        for edge in &mut sample.edges {
            edge.2 = 1.0;
        }
        check(seed, &sample, &text, import_dot(&text));
    }
}

#[test]
fn json_keeps_ids_and_values() {
    for seed in 0..CASES {
        let sample = string_sample(&mut StdRng::seed_from_u64(seed));
        let text = export_json(&sample);
        check(seed, &sample, &text, import_json(&text));
    }
}

#[test]
fn graphml_keeps_ids_and_values() {
    for seed in 0..CASES {
        let sample = string_sample(&mut StdRng::seed_from_u64(seed));
        let text = export_graphml(&sample);
        check(seed, &sample, &text, import_graphml(&text));
    }
}

#[test]
fn gexf_keeps_ids_and_values() {
    for seed in 0..CASES {
        let sample = string_sample(&mut StdRng::seed_from_u64(seed));
        let text = export_gexf(&sample);
        check(seed, &sample, &text, import_gexf(&text));
    }
}

/// Every format: its name, a document, where its graph starts, and its importer.
type Document = (&'static str, String, usize, fn(&str) -> bool);

fn documents(seed: u64) -> Vec<Document> {
    let mut random = StdRng::seed_from_u64(seed);
    let numbers = sample(&mut random, |random| random.random::<i64>());
    let strings = string_sample(&mut random);
    let gml = export_gml(&numbers, false);
    // A GML document may end before its graph starts.
    let start = gml.find("graph\n[").unwrap() + "graph\n[".len();
    vec![
        ("gml", gml, start, |text| import_gml(text).is_ok()),
        ("dot", export_dot(&strings), 0, |text| {
            import_dot(text).is_ok()
        }),
        ("json", export_json(&strings), 0, |text| {
            import_json(text).is_ok()
        }),
        ("graphml", export_graphml(&strings), 0, |text| {
            import_graphml(text).is_ok()
        }),
        ("gexf", export_gexf(&strings), 0, |text| {
            import_gexf(text).is_ok()
        }),
    ]
}

#[test]
fn truncated_documents_are_errors() {
    for seed in 0..4 {
        for (name, text, start, imports) in documents(seed) {
            assert!(imports(&text), "{name}");
            let text = text.trim_end();
            for end in (start..text.len()).filter(|end| text.is_char_boundary(*end)) {
                assert!(!imports(&text[..end]), "{name}\n{}", &text[..end]);
            }
        }
    }
}

#[test]
fn damaged_documents_do_not_panic() {
    for seed in 0..40 {
        let mut random = StdRng::seed_from_u64(seed);
        for (_, text, _, imports) in documents(seed) {
            let characters: Vec<char> = text.chars().collect();
            for _ in 0..50 {
                let mut damaged = characters.clone();
                for _ in 0..random.random_range(1..4) {
                    // Replace a random part by a special piece or by another part of the document.
                    let mut span = || {
                        let start = random.random_range(0..damaged.len());
                        start..(start + random.random_range(0..12)).min(damaged.len())
                    };
                    let (cut, copy) = (span(), span());
                    let piece: Vec<char> = if random.random_bool(0.5) {
                        damaged[copy].to_vec()
                    } else {
                        PIECES[random.random_range(0..PIECES.len())]
                            .chars()
                            .collect()
                    };
                    damaged.splice(cut, piece);
                    if damaged.is_empty() {
                        break;
                    }
                }
                imports(&damaged.iter().collect::<String>());
            }
        }
    }
}
