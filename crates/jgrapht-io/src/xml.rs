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

//! XML escaping shared by GraphML and GEXF.

/// Escapes `value` for an XML text or a double-quoted XML attribute.
///
/// An XML reader turns `\r` into a newline, and newlines and tabs in attributes into spaces, unless
/// they are character references.
fn escape(value: &str, in_attribute: bool) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\r' => output.push_str("&#13;"),
            '\n' if in_attribute => output.push_str("&#10;"),
            '\t' if in_attribute => output.push_str("&#9;"),
            _ => output.push(character),
        }
    }
    output
}

/// Escapes the text of an element.
pub(crate) fn escape_text(value: &str) -> String {
    escape(value, false)
}

/// Escapes the value of an attribute.
pub(crate) fn escape_attribute(value: &str) -> String {
    escape(value, true)
}
