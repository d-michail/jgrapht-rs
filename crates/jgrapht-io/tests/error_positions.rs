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
//! Syntax errors of the text formats name the line and the column. The messages promise the prefix
//! `FORMAT line L, column C:`, which is what these tests check.

use jgrapht::{DefaultEdge, DiGraph};
use jgrapht_io::dot::{DotImporter, read_header};
use jgrapht_io::gml::GmlImporter;
use jgrapht_io::json::JsonImporter;
use jgrapht_io::{GraphImporter, IoError, Result};

fn check(result: Result<()>, format: &str, input: &str, (line, column): (usize, usize)) {
    let prefix = format!("{format} line {line}, column {column}: ");
    match result {
        Err(IoError::Import(message)) if message.starts_with(&prefix) => {}
        other => panic!("{input:?}: expected {prefix:?}, got {other:?}"),
    }
}

fn target() -> DiGraph<usize> {
    DiGraph::<usize>::pseudo().with_vertex_factory(|id| id as usize)
}

#[test]
fn gml() {
    for (input, position) in [
        ("graph [\n  node [ id ? ]\n]", (2, 13)),
        ("graph [\r\n  node [ id ? ]\r\n]", (2, 13)),
        ("graph [ é \"日本\" ? ]", (1, 16)),
        ("graph [\n label \"open\n ]", (2, 8)),
        ("graph [\n", (2, 1)),
        ("graph", (1, 6)),
        ("graph [ ] ]", (1, 11)),
        ("graph [ # comment ?\n?", (2, 1)),
    ] {
        let result = GmlImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input);
        check(result, "GML", input, position);
    }
}

#[test]
fn json() {
    for (input, position) in [
        ("{\n  \"nodes\": ?\n}", (2, 12)),
        ("{\"é\": 日}", (1, 7)),
        ("{\n \"open", (2, 2)),
        ("[1,\n2", (2, 2)),
        ("{} x", (1, 4)),
        ("[\"ab\\x\"]", (1, 5)),
        ("[\"\\ud800\"]", (1, 3)),
        ("[\"\\u+123\"]", (1, 3)),
        ("[\"a\nb\"]", (1, 4)),
        ("[1.]", (1, 4)),
        ("", (1, 1)),
    ] {
        let result = JsonImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input);
        check(result, "JSON", input, position);
    }
}

#[test]
fn dot() {
    for (input, position) in [
        ("digraph {\n  a -> ;\n}", (2, 8)),
        ("digraph { \"é\" -> ]", (1, 18)),
        ("digraph {\n a [x=\"open]\n}", (2, 7)),
        ("digraph {\n /* open", (2, 2)),
        ("digraph { a [x=<b> <]; }", (1, 20)),
        ("digraph { a [x y] }", (1, 16)),
        ("digraph {\n a\n", (3, 1)),
        ("digraph { a } b", (1, 15)),
        ("digraph { 1a }", (1, 11)),
        ("tree { }", (1, 1)),
    ] {
        let result = DotImporter::<usize, DefaultEdge>::new().import_str(&mut target(), input);
        check(result, "DOT", input, position);
    }
    check(
        read_header("strict\n x").map(|_| ()),
        "DOT",
        "header",
        (2, 2),
    );
}
