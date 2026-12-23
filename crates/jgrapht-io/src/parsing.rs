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

//! Error positions and the nesting limit shared by the text parsers.

use crate::IoError;

/// How deeply the GML, JSON and DOT importers accept nested input.
///
/// GML lists, JSON arrays and objects, and DOT blocks can contain one another without limit, and an
/// unlimited recursive reader would overflow the stack, which aborts the process. Input nested
/// deeper than this is an [`IoError::Import`]. The outermost list, value or block counts as one
/// level.
pub const MAX_NESTING_DEPTH: usize = 128;

/// A syntax error at byte `offset` of `text`, reported as a line and a column.
///
/// Both count from one, and columns count characters. An offset past the end means the end.
pub(crate) fn parse_error(
    format: &str,
    text: &str,
    offset: usize,
    message: impl std::fmt::Display,
) -> IoError {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let column = before[line_start..].chars().count() + 1;
    IoError::Import(format!("{format} line {line}, column {column}: {message}"))
}

/// The error for input nested deeper than [`MAX_NESTING_DEPTH`].
pub(crate) fn too_deep(format: &str, text: &str, offset: usize) -> IoError {
    parse_error(
        format,
        text,
        offset,
        format_args!("nested more than {MAX_NESTING_DEPTH} levels deep"),
    )
}
