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

//! Deeply nested input is an error; it must not overflow the stack, which would abort the process.

use jgrapht::{DefaultEdge, DiGraph};
use jgrapht_io::dot::DotImporter;
use jgrapht_io::gexf::GexfImporter;
use jgrapht_io::gml::GmlImporter;
use jgrapht_io::graphml::GraphMlImporter;
use jgrapht_io::json::JsonImporter;
use jgrapht_io::{GraphImporter, IoError, MAX_NESTING_DEPTH, Result};

const DEEP: usize = 200_000;

fn target() -> DiGraph<usize> {
    DiGraph::<usize>::pseudo()
        .weighted()
        .with_vertex_factory(|id| id as usize)
}

fn gml(input: &str) -> Result<()> {
    GmlImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input)
}
fn json(input: &str) -> Result<()> {
    JsonImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input)
}
fn dot(input: &str) -> Result<()> {
    DotImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input)
}

fn assert_import_error(name: &str, result: Result<()>) {
    assert!(
        matches!(result, Err(IoError::Import(_))),
        "{name}: {result:?}"
    );
}

/// A document whose innermost level is number `levels`: complete, or cut off there.
struct Nested {
    name: &'static str,
    import: fn(&str) -> Result<()>,
    /// The text before the nested part, which opens the first level.
    prefix: &'static str,
    open: &'static str,
    middle: &'static str,
    close: &'static str,
    suffix: &'static str,
}

impl Nested {
    fn truncated(&self, levels: usize) -> String {
        format!("{}{}", self.prefix, self.open.repeat(levels - 1))
    }
    fn complete(&self, levels: usize) -> String {
        let close = self.close.repeat(levels - 1);
        format!(
            "{}{}{close}{}",
            self.truncated(levels),
            self.middle,
            self.suffix
        )
    }
}

const JSON_PREFIX: &str = "{\"nodes\":[],\"edges\":[],\"x\":";

const DOCUMENTS: [Nested; 6] = [
    nested("gml", gml, "graph [ ", ["a [ ", "", "] ", "]"]),
    nested("json arrays", json, JSON_PREFIX, ["[", "1", "]", "}"]),
    nested(
        "json objects",
        json,
        JSON_PREFIX,
        ["{\"a\":", "1", "}", "}"],
    ),
    nested("dot blocks", dot, "digraph {", ["{", "", "}", "}"]),
    nested(
        "dot subgraphs",
        dot,
        "digraph {",
        ["subgraph s {", "a", "}", "}"],
    ),
    nested("dot endpoints", dot, "digraph {", ["a -> {", "b", "}", "}"]),
];

const fn nested(
    name: &'static str,
    import: fn(&str) -> Result<()>,
    prefix: &'static str,
    [open, middle, close, suffix]: [&'static str; 4],
) -> Nested {
    Nested {
        name,
        import,
        prefix,
        open,
        middle,
        close,
        suffix,
    }
}

#[test]
fn nesting_beyond_the_limit_is_an_error() {
    for document in DOCUMENTS {
        for levels in [MAX_NESTING_DEPTH + 1, DEEP] {
            for text in [document.truncated(levels), document.complete(levels)] {
                assert_import_error(document.name, (document.import)(&text));
            }
        }
    }
}

#[test]
fn nesting_up_to_the_limit_is_read() {
    // A 1 MB stack, the usual size of the main thread on Windows, has to be enough.
    std::thread::Builder::new()
        .stack_size(1_000_000)
        .spawn(|| {
            for document in DOCUMENTS {
                let truncated = document.truncated(MAX_NESTING_DEPTH);
                assert_import_error(document.name, (document.import)(&truncated));
                let complete = document.complete(MAX_NESTING_DEPTH);
                (document.import)(&complete)
                    .unwrap_or_else(|error| panic!("{}: {error}", document.name));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn deeply_nested_xml_does_not_overflow() {
    let nodes = "<node id=\"1\"><graph>".repeat(DEEP);
    let result = GraphMlImporter::<usize, DefaultEdge>::new()
        .import_str(&mut target(), &format!("<graphml><graph>{nodes}"));
    assert!(result.is_err());
    let nodes = "<node id=\"1\"><nodes>".repeat(DEEP);
    let _ = GexfImporter::<usize, DefaultEdge>::new()
        .import_str(&mut target(), &format!("<gexf><graph><nodes>{nodes}"));
    // HTML identifiers nest too.
    let html = format!(
        "digraph {{ a [x={}{}] }}",
        "<".repeat(DEEP),
        ">".repeat(DEEP)
    );
    dot(&html).unwrap();
}
