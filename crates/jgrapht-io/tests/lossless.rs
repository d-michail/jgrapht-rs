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

//! Exported files hold the whole graph, or the export fails; importers do not drop what they read.

use indexmap::IndexMap;
use jgrapht::{DefaultEdge, DiGraph, Graph, GraphExt, GraphMut, UGraph};
use jgrapht_io::csv::{CsvExporter, CsvFormat, VisioExporter};
use jgrapht_io::dimacs::{
    DimacsEventDrivenImporter, DimacsExporter, DimacsImporter, DimacsParameter,
};
use jgrapht_io::dot::{DotExporter, DotImporter, DotSubgraph, is_valid_id};
use jgrapht_io::gexf::{GexfAttributeCategory, GexfAttributeType, GexfExporter, GexfImporter};
use jgrapht_io::gml::{GmlExporter, GmlParameter};
use jgrapht_io::graph6::{Graph6EventDrivenImporter, Graph6Exporter, Graph6Format, Graph6Importer};
use jgrapht_io::graphml::{AttributeCategory, GraphMlExporter, GraphMlImporter};
use jgrapht_io::json::{JsonExporter, JsonImporter};
use jgrapht_io::lemon::LemonExporter;
use jgrapht_io::matrix::{MatrixExporter, MatrixFormat};
use jgrapht_io::{
    Attribute, AttributeMap, AttributeType, EventDrivenImporter, GraphExporter, GraphImporter,
    ImportEvent, IoError,
};
use std::cell::RefCell;
use std::rc::Rc;

type G = DiGraph<String>;

fn attributes(values: &[(&str, Attribute)]) -> AttributeMap {
    values
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

/// The directed multigraph with the given edges, whose vertices are their endpoints.
fn graph(edges: &[(&str, &str)]) -> G {
    let mut graph = G::pseudo().weighted();
    for (source, target) in edges {
        graph.add_vertex((*source).to_owned());
        graph.add_vertex((*target).to_owned());
        graph
            .add_edge(&(*source).to_owned(), &(*target).to_owned())
            .unwrap();
    }
    graph
}

fn is_export_error<T: std::fmt::Debug>(result: Result<T, IoError>) {
    assert!(matches!(result, Err(IoError::Export(_))), "{result:?}");
}

/// What an importer reported: the graph, and the attributes as `element.key=value`.
struct Read {
    graph: G,
    attributes: Vec<String>,
}

impl Read {
    fn has(&self, attribute: &str) -> bool {
        self.attributes.iter().any(|a| a == attribute)
    }
}

macro_rules! read {
    ($importer:expr, $text:expr) => {{
        let mut graph = G::pseudo().weighted();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut importer = $importer;
        importer.set_vertex_factory(str::to_owned);
        let sink = seen.clone();
        importer.set_graph_attribute_consumer(move |key, value| {
            sink.borrow_mut().push(format!("graph.{key}={value}"));
            Ok(())
        });
        let sink = seen.clone();
        importer.set_vertex_attribute_consumer(move |vertex, key, value| {
            sink.borrow_mut().push(format!("{vertex}.{key}={value}"));
            Ok(())
        });
        let sink = seen.clone();
        importer.set_edge_attribute_consumer(move |_: &DefaultEdge, key, value| {
            sink.borrow_mut().push(format!("edge.{key}={value}"));
            Ok(())
        });
        importer.import_str(&mut graph, $text).map(|()| Read {
            graph,
            attributes: seen.take(),
        })
    }};
}

// ---------------------------------------------------------------- GEXF

#[test]
fn gexf_vertex_labels_are_the_label_attributes() {
    let mut exporter = GexfExporter::new();
    exporter.set_vertex_id_provider(String::clone);
    exporter.set_vertex_attribute_provider(|vertex: &String| {
        if vertex == "a" {
            attributes(&[("label", "A & \"B\"".into())])
        } else {
            AttributeMap::new()
        }
    });
    let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
    assert!(text.contains("<node id=\"b\" label=\"b\"/>"), "{text}");
    let read = read!(GexfImporter::new(), &text).unwrap();
    assert!(read.has("a.label=A & \"B\"") && read.has("b.label=b"));
}

#[test]
fn gexf_defaults_are_read() {
    let mut exporter = GexfExporter::new();
    exporter.set_vertex_id_provider(String::clone);
    for category in [GexfAttributeCategory::Node, GexfAttributeCategory::Edge] {
        exporter
            .register_attribute(
                "c",
                category,
                GexfAttributeType::String,
                Some(" r&<d ".into()),
                None,
            )
            .unwrap();
    }
    exporter.set_vertex_attribute_provider(|vertex: &String| {
        let value = if vertex == "a" { " r&<d " } else { "blue" };
        attributes(&[("c", value.into())])
    });
    exporter.set_edge_attribute_provider(|_| attributes(&[("c", " r&<d ".into())]));
    let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
    assert_eq!(text.matches("<attvalue ").count(), 1, "{text}");
    let read = read!(GexfImporter::new(), &text).unwrap();
    for expected in ["a.c= r&<d ", "b.c=blue", "edge.c= r&<d "] {
        assert!(read.has(expected), "{expected}: {:?}", read.attributes);
    }
}

#[test]
fn gexf_defaults_have_the_declared_type() {
    let text = "<gexf><graph><attributes class=\"node\"><attribute id=\"0\" title=\"n\" \
                type=\"integer\"><default>\n 7 </default></attribute><attribute id=\"1\" \
                title=\"s\" type=\"string\"><default/></attribute></attributes><nodes>\
                <node id=\"a\"/></nodes></graph></gexf>";
    let read = read!(GexfImporter::new(), text).unwrap();
    assert!(
        read.has("a.n=7") && read.has("a.s="),
        "{:?}",
        read.attributes
    );
}

// ---------------------------------------------------------------- GraphML and XML

#[test]
fn graphml_defaults_apply_to_the_graph() {
    for category in [AttributeCategory::Graph, AttributeCategory::All] {
        let mut exporter = GraphMlExporter::<String, DefaultEdge>::new();
        exporter
            .register_attribute("c", category, AttributeType::String, Some("red".into()))
            .unwrap();
        exporter.set_graph_attribute_provider(|| attributes(&[("c", "red".into())]));
        let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
        assert!(!text.contains("<data"), "{text}");
        let read = read!(GraphMlImporter::new(), &text).unwrap();
        assert!(read.has("graph.c=red"), "{:?}", read.attributes);
    }
}

#[test]
fn graphml_reads_empty_data_elements() {
    let text = "<graphml><key id=\"k\" for=\"node\" attr.name=\"s\" attr.type=\"string\">\
                <default>d</default></key><graph edgedefault=\"directed\"><node id=\"a\">\
                <data key=\"k\"/></node><node id=\"b\"/></graph></graphml>";
    let read = read!(GraphMlImporter::new(), text).unwrap();
    assert!(
        read.has("a.s=") && read.has("b.s=d"),
        "{:?}",
        read.attributes
    );
}

#[test]
fn graphml_declares_only_types_it_has() {
    for kind in [
        AttributeType::Html,
        AttributeType::Unknown,
        AttributeType::Null,
        AttributeType::Identifier,
    ] {
        let mut exporter = GraphMlExporter::<String, DefaultEdge>::new();
        exporter
            .register_attribute("h", AttributeCategory::Node, kind, None)
            .unwrap();
        let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
        assert!(text.contains("attr.type=\"string\""), "{text}");
    }
}

#[test]
fn xml_exporters_reject_characters_that_xml_cannot_hold() {
    for value in ["\0", "a\u{1}", "\u{b}b", "\u{1f}", "\u{ffff}"] {
        let text = move |_: &String| attributes(&[("s", value.into())]);
        let mut graphml = GraphMlExporter::<String, DefaultEdge>::new();
        graphml
            .register_attribute("s", AttributeCategory::Node, AttributeType::String, None)
            .unwrap();
        graphml.set_vertex_attribute_provider(text);
        is_export_error(graphml.export_to_string(&graph(&[("a", "b")])));
        let mut gexf = GexfExporter::<String, DefaultEdge>::new();
        gexf.register_attribute(
            "s",
            GexfAttributeCategory::Node,
            GexfAttributeType::String,
            None,
            None,
        )
        .unwrap();
        gexf.set_vertex_attribute_provider(text);
        is_export_error(gexf.export_to_string(&graph(&[("a", "b")])));
    }
}

// ---------------------------------------------------------------- DOT

#[test]
fn dot_attribute_names_are_quoted_when_needed() {
    let names = ["x y", "node", "a-b", "é", "q\"", "", "plain", "1.5"];
    let values: Vec<_> = names.iter().map(|name| (*name, "v".into())).collect();
    let values = attributes(&values);
    let mut exporter = DotExporter::with_vertex_id_provider(String::clone);
    let (on_graph, on_vertex, on_edge) = (values.clone(), values.clone(), values);
    exporter.set_graph_attribute_provider(move || on_graph.clone());
    exporter.set_vertex_attribute_provider(move |_| on_vertex.clone());
    exporter.set_edge_attribute_provider(move |_| on_edge.clone());
    let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
    for part in [
        "\"x y\"=\"v\"",
        "\"node\"=\"v\"",
        " plain=\"v\"",
        "  \"x y\"=v;",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    let read = read!(DotImporter::new(), &text).unwrap();
    for element in ["graph", "a", "b", "edge"] {
        for name in names {
            assert!(read.has(&format!("{element}.{name}=v")), "{element} {name}");
        }
    }
    // a name that is already in quotes is written as it is
    exporter.set_edge_attribute_provider(|_| attributes(&[("\"x y\"", "v".into())]));
    let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
    assert!(text.contains("a -> b [ \"x y\"=\"v\" ]"), "{text}");
}

#[test]
fn dot_identifier_values_are_quoted_when_needed() {
    let identifier = |value: &str| Attribute::new(value, AttributeType::Identifier);
    let values = attributes(&[
        ("k", identifier("a b")),
        ("l", identifier("edge")),
        ("m", identifier("red")),
    ]);
    let mut exporter = DotExporter::with_vertex_id_provider(String::clone);
    let on_graph = values.clone();
    exporter.set_graph_attribute_provider(move || on_graph.clone());
    exporter.set_vertex_attribute_provider(move |_| values.clone());
    let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
    assert!(text.contains("a [ k=\"a b\" l=\"edge\" m=red ];"), "{text}");
    assert!(
        text.contains("  k=\"a b\";\n  l=\"edge\";\n  m=red;\n"),
        "{text}"
    );
}

#[test]
fn dot_html_values_stay_html() {
    for value in ["<b>x</b>", "plain", "<br/>", "a 5\" pipe", ""] {
        let html = attributes(&[("label", Attribute::new(value, AttributeType::Html))]);
        let mut exporter = DotExporter::with_vertex_id_provider(String::clone);
        let on_graph = html.clone();
        exporter.set_graph_attribute_provider(move || on_graph.clone());
        exporter.set_vertex_attribute_provider(move |_| html.clone());
        let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
        assert_eq!(
            text.matches(&format!("label=<{value}>")).count(),
            3,
            "{text}"
        );

        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut importer = DotImporter::<String, DefaultEdge>::new();
        importer.set_vertex_factory(str::to_owned);
        let sink = seen.clone();
        importer.set_graph_attribute_consumer(move |_, value| {
            sink.borrow_mut().push(value.clone());
            Ok(())
        });
        let sink = seen.clone();
        importer.set_vertex_attribute_consumer(move |_, _, value| {
            sink.borrow_mut().push(value.clone());
            Ok(())
        });
        importer.import_str(&mut G::pseudo(), &text).unwrap();
        let expected = Attribute::new(value, AttributeType::Html);
        let count = seen.borrow().iter().filter(|v| **v == expected).count();
        assert_eq!(count, 3, "{:?}", seen.borrow());
    }
    // a graph attribute may bring its own angle brackets, as before
    let mut exporter = DotExporter::<String, DefaultEdge>::new();
    exporter.set_graph_attribute_provider(|| {
        attributes(&[("label", Attribute::new("<<b>x</b>>", AttributeType::Html))])
    });
    let text = exporter.export_to_string(&graph(&[])).unwrap();
    assert!(text.contains("  label=<<b>x</b>>;"), "{text}");
}

#[test]
fn dot_rejects_unbalanced_html() {
    for value in ["a > b", "<b", "></b><"] {
        let mut exporter = DotExporter::<String, DefaultEdge>::new();
        let html = attributes(&[("label", Attribute::new(value, AttributeType::Html))]);
        exporter.set_vertex_attribute_provider(move |_| html.clone());
        is_export_error(exporter.export_to_string(&graph(&[("a", "b")])));
    }
    assert!(!is_valid_id("<a>b>") && !is_valid_id("<<a>") && is_valid_id("<<a>>"));
}

#[test]
fn dot_subgraphs_add_no_vertices_and_edges() {
    for simple in [false, true] {
        let mut graph = if simple { G::simple() } else { G::pseudo() };
        for vertex in ["a", "b", "c"] {
            graph.add_vertex(vertex.to_owned());
        }
        let mut edges = Vec::new();
        for (source, target) in [("a", "b"), ("b", "c")] {
            let edge = graph.add_edge(&source.to_owned(), &target.to_owned());
            edges.push(edge.unwrap().unwrap());
        }
        let mut first = DotSubgraph::new(["a".to_owned(), "b".to_owned()], [edges[0]]);
        first.cluster_attributes = attributes(&[("label", "L".into())]);
        let second = DotSubgraph::new(["b".to_owned()], [edges[0]]);
        let mut exporter = DotExporter::with_vertex_id_provider(String::clone);
        exporter.set_edge_attribute_provider(|_| attributes(&[("k", "v".into())]));
        exporter.set_subgraph_provider(move || {
            IndexMap::from([
                ("cluster_1".to_owned(), first.clone()),
                ("cluster_2".to_owned(), second.clone()),
            ])
        });
        let text = exporter.export_to_string(&graph).unwrap();
        assert!(
            text.contains(
                "subgraph cluster_1 {\n    graph [ label=\"L\" ];\n    a;\n    b;\n    a -> b"
            ),
            "{text}"
        );
        let read = read!(DotImporter::new(), &text).unwrap();
        assert_eq!(
            (read.graph.vertex_count(), read.graph.edge_count()),
            (3, 2),
            "{text}"
        );
        assert_eq!(
            read.attributes.iter().filter(|a| *a == "edge.k=v").count(),
            2
        );
    }
}

#[test]
fn dot_merges_the_attributes_of_repeated_strict_edges() {
    let text = "strict digraph { a -> b [k=1 l=1]; a -> b [k=2 m=3]; b -> a }";
    let read = read!(DotImporter::new(), text).unwrap();
    assert_eq!(read.graph.edge_count(), 2);
    for expected in ["edge.k=2", "edge.l=1", "edge.m=3"] {
        assert!(read.has(expected), "{:?}", read.attributes);
    }
}

// ---------------------------------------------------------------- graph6

#[test]
fn sparse6_keeps_every_small_graph() {
    for n in 1..=16usize {
        let pairs: Vec<_> = (0..n)
            .flat_map(|high| (0..=high).map(move |low| (low, high)))
            .collect();
        // all graphs with up to 4 vertices, then all with at most two edges
        let edge_sets: Vec<Vec<(usize, usize)>> = if n <= 4 {
            (0u32..1 << pairs.len())
                .map(|mask| {
                    let chosen = pairs.iter().enumerate();
                    chosen
                        .filter(|(bit, _)| mask >> bit & 1 == 1)
                        .map(|(_, pair)| *pair)
                        .collect()
                })
                .collect()
        } else {
            let two = (0..pairs.len()).flat_map(|j| (0..=j).map(move |i| (i, j)));
            two.map(|(i, j)| vec![pairs[i], pairs[j]])
                .chain(pairs.iter().map(|pair| vec![*pair]))
                .collect()
        };
        for expected in edge_sets {
            let mut graph = UGraph::<usize>::pseudo();
            for vertex in 0..n {
                graph.add_vertex(vertex);
            }
            for (low, high) in &expected {
                graph.add_edge(low, high).unwrap();
            }
            let text = Graph6Exporter::new(Graph6Format::Sparse6)
                .export_to_string(&graph)
                .unwrap();
            let mut copy = UGraph::<usize>::pseudo();
            let mut importer = Graph6Importer::new();
            importer.set_vertex_factory(|id| id);
            importer.import_str(&mut copy, &text).unwrap();
            let mut edges: Vec<_> = copy
                .edges_cloned()
                .map(|edge| {
                    let source = *copy.edge_source(&edge).unwrap();
                    let target = *copy.edge_target(&edge).unwrap();
                    (source.min(target), source.max(target))
                })
                .collect();
            edges.sort_by_key(|(low, high)| (*high, *low));
            assert_eq!((copy.vertex_count(), edges), (n, expected), "{text}");
        }
    }
}

#[test]
fn graph6_checks_the_length_before_it_creates_vertices() {
    // 2^36 - 1 vertices and no adjacency data
    for text in ["~~~~~~~~", "&~~~~~~~~"] {
        let mut vertices = 0u32;
        let result = Graph6EventDrivenImporter::new().import_events(text.as_bytes(), |event| {
            if matches!(event, ImportEvent::Vertex(_)) {
                vertices += 1;
                if vertices > 10 {
                    return Err(IoError::Export("vertices were created".into()));
                }
            }
            Ok(())
        });
        assert!(matches!(result, Err(IoError::Import(_))), "{result:?}");
    }
}

#[test]
fn matrices_reject_parallel_edges() {
    let parallel = graph(&[("a", "b"), ("a", "b")]);
    is_export_error(Graph6Exporter::new(Graph6Format::Digraph6).export_to_string(&parallel));
    is_export_error(CsvExporter::new(CsvFormat::Matrix).export_to_string(&parallel));
    let opposite = graph(&[("a", "b"), ("b", "a"), ("a", "a")]);
    Graph6Exporter::new(Graph6Format::Digraph6)
        .export_to_string(&opposite)
        .unwrap();
    CsvExporter::new(CsvFormat::Matrix)
        .export_to_string(&opposite)
        .unwrap();
}

// ---------------------------------------------------------------- identifiers

#[test]
fn exporters_reject_duplicate_vertex_identifiers() {
    let graph = graph(&[("a", "b")]);
    let same = |_: &String| "1".to_owned();
    is_export_error(DotExporter::with_vertex_id_provider(same).export_to_string(&graph));
    is_export_error(GraphMlExporter::with_vertex_id_provider(same).export_to_string(&graph));
    is_export_error(JsonExporter::with_vertex_id_provider(same).export_to_string(&graph));
    is_export_error(LemonExporter::with_vertex_id_provider(same).export_to_string(&graph));
    is_export_error(VisioExporter::with_vertex_id_provider(same).export_to_string(&graph));
    is_export_error(DimacsExporter::with_vertex_id_provider(same).export_to_string(&graph));
    for format in [
        MatrixFormat::SparseAdjacency,
        MatrixFormat::SparseLaplacian,
        MatrixFormat::SparseNormalizedLaplacian,
    ] {
        let mut undirected = UGraph::<String>::simple();
        undirected.add_vertex("a".into());
        undirected.add_vertex("b".into());
        is_export_error(
            MatrixExporter::with_vertex_id_provider(format, same).export_to_string(&undirected),
        );
    }
    for format in [
        CsvFormat::EdgeList,
        CsvFormat::AdjacencyList,
        CsvFormat::Matrix,
    ] {
        let mut exporter = CsvExporter::with_vertex_id_provider(same, format, ',').unwrap();
        is_export_error(exporter.export_to_string(&graph));
    }
    let mut gexf = GexfExporter::new();
    gexf.set_vertex_id_provider(same);
    is_export_error(gexf.export_to_string(&graph));
    // "a" and a are the same DOT identifier
    let mut exporter = DotExporter::with_vertex_id_provider(|vertex: &String| {
        if vertex == "a" { "x" } else { "\"x\"" }.to_owned()
    });
    is_export_error(exporter.export_to_string(&graph));
}

#[test]
fn lemon_quotes_identifiers_that_are_not_words() {
    let text = LemonExporter::with_vertex_id_provider(String::clone)
        .export_to_string(&graph(&[
            ("a b", "tab\t"),
            ("\"q\"", "#c"),
            ("@x", "back\\slash"),
            ("a\"b", "é"),
        ]))
        .unwrap();
    assert!(
        text.contains(
            "label\n\"a b\"\n\"tab\\t\"\n\"\\\"q\\\"\"\n\"#c\"\n\"@x\"\nback\\slash\na\"b\né\n"
        ),
        "{text}"
    );
    assert!(text.contains("\n\"a b\"\t\"tab\\t\"\n"), "{text}");
}

#[test]
fn visio_quotes_identifiers_with_commas() {
    let text = VisioExporter::with_vertex_id_provider(String::clone)
        .export_to_string(&graph(&[("a,b", "c")]))
        .unwrap();
    assert_eq!(
        text,
        "Shape,\"a,b\",,\"a,b\"\nShape,c,,c\nLink,\"a,b-->c\",,,\"a,b\",c\n"
    );
}

#[test]
fn space_separated_formats_reject_identifiers_they_cannot_hold() {
    for id in ["a b", "a\n", "\t"] {
        let provider = move |vertex: &String| format!("{vertex}{id}");
        is_export_error(
            MatrixExporter::with_vertex_id_provider(MatrixFormat::default(), provider)
                .export_to_string(&graph(&[("a", "b")])),
        );
    }
    for id in ["x", "1 2", "-1", "1.5"] {
        let provider = move |vertex: &String| if vertex == "a" { id } else { "7" }.to_owned();
        is_export_error(
            DimacsExporter::with_vertex_id_provider(provider)
                .export_to_string(&graph(&[("a", "b")])),
        );
    }
}

// ---------------------------------------------------------------- DIMACS, JSON, GML

#[test]
fn dimacs_rejects_invalid_weights_and_vertex_zero() {
    let mut graph = DiGraph::<usize>::pseudo().weighted();
    let mut importer = DimacsImporter::new();
    importer.set_vertex_factory(|id| id);
    let result = importer.import_str(&mut graph, "p sp 2 1\na 1 2 zz\n");
    assert!(matches!(result, Err(IoError::Import(_))), "{result:?}");

    // zero-based numbering would give the vertices 0 and 1 the same number
    let result = DimacsEventDrivenImporter::new()
        .renumber_vertices(false)
        .import_events("p edge 2 1\ne 0 1\n".as_bytes(), |_| Ok(()));
    assert!(matches!(result, Err(IoError::Import(_))), "{result:?}");

    let mut exporter = DimacsExporter::new();
    exporter.set_parameter(DimacsParameter::ExportEdgeWeights, true);
    let mut weighted = graph_with_weight(2.5);
    let text = exporter.export_to_string(&weighted).unwrap();
    let mut copy = DiGraph::<usize>::pseudo().weighted();
    importer.import_str(&mut copy, &text).unwrap();
    let edge = copy.edges_cloned().next().unwrap();
    assert_eq!(copy.edge_weight(&edge), Some(2.5));
    weighted.add_vertex("c".into());
}

fn graph_with_weight(weight: f64) -> G {
    let mut graph = graph(&[("a", "b")]);
    let edge = graph.edges_cloned().next().unwrap();
    graph.set_edge_weight(&edge, weight).unwrap();
    graph
}

#[test]
fn json_booleans_follow_their_value() {
    let boolean = |value: &str| Attribute::new(value, AttributeType::Boolean);
    for (value, expected) in [("1", true), ("TRUE", true), ("0", false), ("False", false)] {
        let values = attributes(&[("b", boolean(value))]);
        let mut exporter = JsonExporter::with_vertex_id_provider(String::clone);
        exporter.set_vertex_attribute_provider(move |_| values.clone());
        let text = exporter.export_to_string(&graph(&[("a", "b")])).unwrap();
        let read = read!(JsonImporter::new(), &text).unwrap();
        assert!(read.has(&format!("a.b={expected}")), "{text}");
    }
    let values = attributes(&[("b", boolean("maybe"))]);
    let mut exporter = JsonExporter::<String, DefaultEdge>::new();
    exporter.set_vertex_attribute_provider(move |_| values.clone());
    is_export_error(exporter.export_to_string(&graph(&[("a", "b")])));
}

#[test]
fn json_collection_names_must_be_distinct() {
    for (vertices, edges) in [("x", "x"), ("creator", "edges"), ("nodes", "version")] {
        let mut exporter = JsonExporter::<String, DefaultEdge>::new();
        exporter.set_vertices_collection_name(vertices);
        exporter.set_edges_collection_name(edges);
        is_export_error(exporter.export_to_string(&graph(&[("a", "b")])));
    }
}

#[test]
fn gml_keeps_a_weight_attribute_of_an_unweighted_graph() {
    let mut graph = G::pseudo();
    graph.add_vertex("a".into());
    graph.add_edge(&"a".into(), &"a".into()).unwrap();
    let mut exporter = GmlExporter::new();
    exporter.set_parameter(GmlParameter::ExportEdgeWeights, true);
    exporter.set_parameter(GmlParameter::ExportCustomEdgeAttributes, true);
    exporter.set_edge_attribute_provider(|_| attributes(&[("weight", 7.into())]));
    let text = exporter.export_to_string(&graph).unwrap();
    assert!(text.contains("\t\tweight 7\n"), "{text}");
}
