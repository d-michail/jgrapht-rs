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

//! Graph Modelling Language (GML) import and export.
//!
//! GML is a hierarchical text format for graphs and their attributes. Nested
//! attribute structures which do not have a native [`AttributeType`] are
//! retained as textual values.

#![deny(missing_docs)]

use crate::callbacks::{
    self, EdgeFactory, ElementAttributeConsumer, GraphAttributeConsumer, VertexFactory,
};
use crate::exporter::format_f64;
use crate::parsing::{parse_error, too_deep};
use crate::{
    Attribute, AttributeMap, AttributeType, BaseExporter, CallbackError, GraphExporter,
    GraphImporter, IntegerIdProvider, IoError, MAX_NESTING_DEPTH, Result,
};
use jgrapht::{DefaultEdge, Graph, GraphMut};
use std::borrow::Borrow;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::hash::Hash;
use std::io::{Read, Write};

/// A GML value, borrowed from the input.
#[derive(Debug)]
enum Value<'a> {
    /// The text between the quotes, with its escapes.
    Text(&'a str),
    Number(&'a str),
    List(Vec<Pair<'a>>),
}

type Pair<'a> = (&'a str, Value<'a>);

/// How [`GmlImporter`] decodes strings.
///
/// GML files come in two dialects. The GML specification has no backslash escapes: a string ends
/// at the next `"`, and `"` and `&` inside it are written as the entities `&quot;` and `&amp;`.
/// JGraphT reads backslash escapes and leaves entities alone.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GmlStringSyntax {
    /// Java string escapes, as JGraphT and [`GmlExporter`] use them (the default).
    ///
    /// Decodes `\\`, `\"`, `\'`, `\n`, `\r`, `\t`, `\b`, `\f`, octal escapes and `\uXXXX`. A
    /// backslash that starts none of these is kept. Entities such as `&quot;` are plain text.
    #[default]
    JavaEscapes,
    /// Character entities, as the GML specification defines them.
    ///
    /// Decodes numeric entities (`&#233;`, `&#xe9;`), `&quot;`, `&amp;`, `&lt;`, `&gt;`,
    /// `&apos;` and the names of the ISO 8859-1 characters (`&eacute;`); any other `&` is kept.
    /// Backslashes are plain text. Use it for files of tools that follow the specification.
    Entities,
}

fn is_identifier_byte(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 128
}

struct Parser<'a> {
    text: &'a str,
    input: &'a [u8],
    position: usize,
    depth: usize,
    syntax: GmlStringSyntax,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, syntax: GmlStringSyntax) -> Self {
        Self {
            text,
            input: text.as_bytes(),
            position: 0,
            depth: 0,
            syntax,
        }
    }

    fn error(&self, offset: usize, message: &str) -> IoError {
        parse_error("GML", self.text, offset, message)
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.position).copied()
    }

    fn skip_while(&mut self, accept: impl Fn(&u8) -> bool) {
        while self.input.get(self.position).is_some_and(&accept) {
            self.position += 1;
        }
    }

    fn skip(&mut self) {
        loop {
            self.skip_while(u8::is_ascii_whitespace);
            if self.peek() != Some(b'#') {
                break;
            }
            self.skip_while(|byte| *byte != b'\n');
        }
    }

    fn identifier(&mut self) -> Result<&'a str> {
        let start = self.position;
        self.skip_while(is_identifier_byte);
        if start == self.position {
            return Err(self.error(start, "expected identifier"));
        }
        Ok(&self.text[start..self.position])
    }

    /// Reads a string and returns the text between its quotes.
    fn quoted(&mut self) -> Result<&'a str> {
        let open = self.position;
        self.position += 1;
        while let Some(byte) = self.peek() {
            self.position += 1;
            match byte {
                b'"' => return Ok(&self.text[open + 1..self.position - 1]),
                b'\\'
                    if self.syntax == GmlStringSyntax::JavaEscapes
                        && matches!(self.peek(), Some(b'"' | b'\\')) =>
                {
                    self.position += 1;
                }
                _ => {}
            }
        }
        Err(self.error(open, "unterminated string"))
    }

    /// Reads `[+-] (digits [. digits] | . digits) [(e|E) [+-] digits]`; digits may be missing on
    /// one side of the point.
    fn number(&mut self) -> Result<&'a str> {
        let start = self.position;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.position += 1;
        }
        let digits = |parser: &mut Self| {
            let first = parser.position;
            parser.skip_while(u8::is_ascii_digit);
            parser.position - first
        };
        let mut count = digits(self);
        if self.peek() == Some(b'.') {
            self.position += 1;
            count += digits(self);
        }
        if count == 0 {
            return Err(self.error(start, "expected value"));
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let mantissa_end = self.position;
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            if digits(self) == 0 {
                // Not an exponent but the start of the next key.
                self.position = mantissa_end;
            }
        }
        Ok(&self.text[start..self.position])
    }

    fn value(&mut self) -> Result<Value<'a>> {
        self.skip();
        match self.peek() {
            Some(b'"') => self.quoted().map(Value::Text),
            Some(b'[') => {
                if self.depth == MAX_NESTING_DEPTH {
                    return Err(too_deep("GML", self.text, self.position));
                }
                self.depth += 1;
                self.position += 1;
                let pairs = self.pairs(Some(b']'))?;
                self.position += 1;
                self.depth -= 1;
                Ok(Value::List(pairs))
            }
            Some(_) => self.number().map(Value::Number),
            None => Err(self.error(self.position, "expected value, found the end of the input")),
        }
    }

    /// Reads key-value pairs up to `end`, which `None` makes the end of the input.
    fn pairs(&mut self, end: Option<u8>) -> Result<Vec<Pair<'a>>> {
        let mut pairs = Vec::new();
        loop {
            self.skip();
            let next = self.peek();
            if next == end {
                return Ok(pairs);
            }
            if next.is_none() {
                return Err(self.error(self.position, "unterminated list"));
            }
            let key = self.identifier()?;
            pairs.push((key, self.value()?));
        }
    }

    fn parse(mut self) -> Result<Vec<Pair<'a>>> {
        self.pairs(None)
    }
}

/// The value of `digits` as a number in `radix`, or `None` when they are not all digits.
fn code(digits: Option<&str>, radix: u32) -> Option<u32> {
    let digits = digits?;
    digits
        .chars()
        .all(|digit| digit.is_digit(radix))
        .then(|| u32::from_str_radix(digits, radix).ok())?
}

/// Decodes `uXXXX` (any number of `u`) at the start of `text`; returns the UTF-16 unit and length.
fn unicode_escape(text: &str) -> Option<(u32, usize)> {
    let marks = text.bytes().take_while(|byte| *byte == b'u').count();
    let unit = code(text.get(marks..marks + 4), 16)?;
    (marks > 0).then_some((unit, marks + 4))
}

/// Decodes the escape after a backslash; returns the character and the length read.
fn java_escape(text: &str) -> Option<(char, usize)> {
    let simple = match text.bytes().next()? {
        b'\\' => '\\',
        b'"' => '"',
        b'\'' => '\'',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'u' => {
            let (high, length) = unicode_escape(text)?;
            if let Some(character) = char::from_u32(high) {
                return Some((character, length));
            }
            // A surrogate, which is a character only together with its other half.
            let (low, low_length) = unicode_escape(text[length..].strip_prefix('\\')?)?;
            if !(0xd800..0xdc00).contains(&high) || !(0xdc00..0xe000).contains(&low) {
                return None;
            }
            let character = char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))?;
            return Some((character, length + 1 + low_length));
        }
        first @ b'0'..=b'7' => {
            let longest = if first <= b'3' { 3 } else { 2 };
            let length = text
                .bytes()
                .take(longest)
                .take_while(|byte| matches!(byte, b'0'..=b'7'))
                .count();
            return Some((char::from_u32(code(text.get(..length), 8)?)?, length));
        }
        _ => return None,
    };
    Some((simple, 1))
}

/// The names of the characters 160 to 255.
#[rustfmt::skip]
const LATIN1_ENTITIES: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect",
    "uml", "copy", "ordf", "laquo", "not", "shy", "reg", "macr",
    "deg", "plusmn", "sup2", "sup3", "acute", "micro", "para", "middot",
    "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil",
    "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml",
    "ETH", "Ntilde", "Ograve", "Oacute", "Ocirc", "Otilde", "Ouml", "times",
    "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute", "THORN", "szlig",
    "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml",
    "eth", "ntilde", "ograve", "oacute", "ocirc", "otilde", "ouml", "divide",
    "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
];

/// Decodes the entity after an ampersand; returns the character and the length read.
fn entity(text: &str) -> Option<(char, usize)> {
    // The longest name has 6 letters; the limit keeps the search for the end short.
    let end = text.bytes().take(12).position(|byte| byte == b';')?;
    let name = &text[..end];
    let character = match name {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        _ => {
            let value = if let Some(number) = name.strip_prefix('#') {
                match number.strip_prefix(['x', 'X']) {
                    Some(hex) => code(Some(hex), 16)?,
                    None => code(Some(number), 10)?,
                }
            } else {
                let index = LATIN1_ENTITIES.iter().position(|entity| *entity == name)?;
                160 + u32::try_from(index).ok()?
            };
            char::from_u32(value)?
        }
    };
    Some((character, end + 1))
}

/// Decodes the text between the quotes of a string.
fn decode(raw: &str, syntax: GmlStringSyntax) -> String {
    let marker = match syntax {
        GmlStringSyntax::JavaEscapes => '\\',
        GmlStringSyntax::Entities => '&',
    };
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find(marker) {
        output.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let decoded = match syntax {
            GmlStringSyntax::JavaEscapes => java_escape(rest),
            GmlStringSyntax::Entities => entity(rest),
        };
        if let Some((character, length)) = decoded {
            output.push(character);
            rest = &rest[length..];
        } else {
            output.push(marker);
        }
    }
    output.push_str(rest);
    output
}

fn number<'a>(pairs: &[Pair<'a>], key: &str) -> Option<&'a str> {
    pairs.iter().find_map(|(name, value)| {
        (*name == key)
            .then_some(value)
            .and_then(|value| match value {
                Value::Number(value) => Some(*value),
                _ => None,
            })
    })
}

fn attribute(value: &Value<'_>, syntax: GmlStringSyntax) -> Attribute {
    match value {
        Value::Text(value) => Attribute::from(decode(value, syntax)),
        Value::Number(value) if value.parse::<i32>().is_ok() => {
            Attribute::new(*value, AttributeType::Int)
        }
        Value::Number(value) if value.parse::<i64>().is_ok() => {
            Attribute::new(*value, AttributeType::Long)
        }
        Value::Number(value) => Attribute::new(*value, AttributeType::Double),
        Value::List(_) => Attribute::new(format_value(value), AttributeType::Unknown),
    }
}

/// Writes a nested value as GML, with the strings as they are in the input.
fn format_value(value: &Value<'_>) -> String {
    match value {
        Value::Text(value) => format!("\"{value}\""),
        Value::Number(value) => (*value).to_owned(),
        Value::List(pairs) => format!(
            "[ {} ]",
            pairs
                .iter()
                .map(|(key, value)| format!("{key} {}", format_value(value)))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    }
}

fn attributes(pairs: &[Pair<'_>], reserved: &[&str], syntax: GmlStringSyntax) -> AttributeMap {
    pairs
        .iter()
        .filter(|(key, _)| !reserved.contains(key))
        .map(|(key, value)| ((*key).to_owned(), attribute(value, syntax)))
        .collect()
}

/// Imports a graph from Graph Modelling Language (GML).
///
/// The destination graph must support the features present in the input, such
/// as loops and parallel edges. Numeric `weight` attributes are applied when
/// the destination is weighted. Other node and edge attributes are reported to
/// the configured consumers; nested structures are represented as strings, with
/// their own strings as they are written in the input.
/// Node identifiers are also reported as an `ID` vertex attribute. As in JGraphT,
/// an edge without an integer `source` and `target` is skipped.
///
/// Numbers may have a sign and an exponent. Strings are decoded as
/// [`GmlStringSyntax`] describes. Lists may be nested
/// [`MAX_NESTING_DEPTH`] levels deep. Syntax errors are [`IoError::Import`]
/// with a message that starts with `GML line L, column C:`.
pub struct GmlImporter<V, E = DefaultEdge> {
    vertex_factory: Option<VertexFactory<V, i64>>,
    edge_factory: Option<EdgeFactory<E>>,
    graph_attribute_consumer: Option<GraphAttributeConsumer>,
    vertex_attribute_consumer: Option<ElementAttributeConsumer<V>>,
    edge_attribute_consumer: Option<ElementAttributeConsumer<E>>,
    string_syntax: GmlStringSyntax,
}

impl<V, E> GmlImporter<V, E> {
    /// Creates an importer which uses the destination graph's suppliers.
    pub fn new() -> Self {
        Self {
            vertex_factory: None,
            edge_factory: None,
            graph_attribute_consumer: None,
            vertex_attribute_consumer: None,
            edge_attribute_consumer: None,
            string_syntax: GmlStringSyntax::default(),
        }
    }

    /// Sets how strings are decoded: with Java escapes (the default) or with the entities of the
    /// GML specification.
    pub fn set_string_syntax(&mut self, syntax: GmlStringSyntax) {
        self.string_syntax = syntax;
    }

    /// Sets a factory which creates vertices from numeric GML node identifiers.
    ///
    /// The importer also invokes the factory for vertices referenced by edges
    /// but not explicitly declared by a `node` block.
    pub fn set_vertex_factory(&mut self, mut factory: impl FnMut(i64) -> V + 'static) {
        self.vertex_factory = Some(Box::new(move |id, _| Ok(factory(*id))));
    }

    /// Like [`set_vertex_factory`](Self::set_vertex_factory) for a factory that can fail, for
    /// example when it parses the identifier. Its error stops the import and is returned as
    /// [`IoError::Callback`] with the factory's error as the source.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn try_set_vertex_factory(
        &mut self,
        mut factory: impl FnMut(i64) -> std::result::Result<V, crate::CallbackError> + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, _| factory(*id)));
    }

    /// Sets a factory which creates vertices from their identifiers and attributes.
    ///
    /// The attribute map has every member of the `node` block except `id`; it is empty for a
    /// vertex that only an edge mentions. This replaces any other vertex factory.
    pub fn set_vertex_with_attributes_factory(
        &mut self,
        mut factory: impl FnMut(i64, &AttributeMap) -> V + 'static,
    ) {
        self.try_set_vertex_with_attributes_factory(move |id, attributes| {
            Ok(factory(id, attributes))
        });
    }

    /// Like [`set_vertex_with_attributes_factory`](Self::set_vertex_with_attributes_factory) for a
    /// factory that can fail, for example because an attribute is missing or invalid. Its error
    /// stops the import and is returned as [`IoError::Callback`] with the factory's error as the
    /// source.
    pub fn try_set_vertex_with_attributes_factory(
        &mut self,
        mut factory: impl FnMut(i64, &AttributeMap) -> Result<V, CallbackError> + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, attributes| factory(*id, attributes)));
    }

    /// Sets a factory which creates edges from their attributes.
    ///
    /// The attribute map has every member of the `edge` block except `id`, `source` and `target`.
    pub fn set_edge_with_attributes_factory(
        &mut self,
        mut factory: impl FnMut(&AttributeMap) -> E + 'static,
    ) {
        self.try_set_edge_with_attributes_factory(move |attributes| Ok(factory(attributes)));
    }

    /// Like [`set_edge_with_attributes_factory`](Self::set_edge_with_attributes_factory) for a
    /// factory that can fail. Its error stops the import and is returned as [`IoError::Callback`]
    /// with the factory's error as the source.
    pub fn try_set_edge_with_attributes_factory(
        &mut self,
        factory: impl FnMut(&AttributeMap) -> Result<E, CallbackError> + 'static,
    ) {
        self.edge_factory = Some(Box::new(factory));
    }

    /// Sets the consumer notified for every graph attribute: the members of the `graph` block
    /// other than nodes and edges, such as `directed` and `label`.
    ///
    /// An error returned by the consumer stops the import and is returned unchanged.
    pub fn set_graph_attribute_consumer(
        &mut self,
        consumer: impl FnMut(&str, &Attribute) -> Result<()> + 'static,
    ) {
        self.graph_attribute_consumer = Some(Box::new(consumer));
    }

    /// Sets the consumer notified for every vertex attribute.
    ///
    /// The consumer also receives each numeric node identifier under the
    /// attribute name `ID`.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn set_vertex_attribute_consumer(
        &mut self,
        consumer: impl FnMut(&V, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.vertex_attribute_consumer = Some(Box::new(consumer));
    }

    /// Sets the consumer notified for every edge attribute.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn set_edge_attribute_consumer(
        &mut self,
        consumer: impl FnMut(&E, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.edge_attribute_consumer = Some(Box::new(consumer));
    }
}

impl<V, E> Default for GmlImporter<V, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, E, G> GraphImporter<G> for GmlImporter<V, E>
where
    G: GraphMut<Vertex = V, Edge = E>,
    V: Clone,
    E: Clone,
{
    fn import_graph<R: Read>(&mut self, graph: &mut G, mut input: R) -> Result<()> {
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        let syntax = self.string_syntax;
        let document = Parser::new(&text, syntax).parse()?;
        let Some(graph_data) = document.iter().find_map(|(key, value)| match value {
            Value::List(value) if *key == "graph" => Some(value),
            _ => None,
        }) else {
            return Ok(());
        };
        if let Some(consumer) = self.graph_attribute_consumer.as_mut() {
            for (key, value) in attributes(graph_data, &["node", "edge"], syntax) {
                consumer(&key, &value)?;
            }
        }
        let lists = |name: &'static str| {
            graph_data
                .iter()
                .filter_map(move |(key, value)| match value {
                    Value::List(list) if *key == name => Some(list),
                    _ => None,
                })
        };
        let mut vertices = HashMap::new();
        // The largest identifier used so far; nodes without one are numbered after it.
        let mut largest_id = lists("node")
            .filter_map(|node| number(node, "id")?.parse::<i64>().ok())
            .max()
            .unwrap_or(0);
        for node in lists("node") {
            if node
                .iter()
                .any(|(key, value)| *key == "id" && !matches!(value, Value::Number(_)))
            {
                return Err(IoError::Import("invalid type for GML node id".into()));
            }
            let id = if let Some(id) = number(node, "id") {
                id.parse::<i64>()
                    .map_err(|_| IoError::Import("invalid GML node id".into()))?
            } else {
                largest_id = largest_id.checked_add(1).ok_or_else(|| {
                    IoError::Import("no identifier is left for a GML node without id".into())
                })?;
                largest_id
            };
            if vertices.contains_key(&id) {
                return Err(IoError::Import(format!("duplicate GML node id {id}")));
            }
            let vertex = self.add_vertex(graph, id, &attributes(node, &["id"], syntax))?;
            vertices.insert(id, vertex);
        }
        for edge in lists("edge") {
            let endpoint = |key| number(edge, key)?.parse::<i64>().ok();
            let (Some(source), Some(target)) = (endpoint("source"), endpoint("target")) else {
                continue;
            };
            for id in [source, target] {
                if let Entry::Vacant(entry) = vertices.entry(id) {
                    entry.insert(self.add_vertex(graph, id, &AttributeMap::new())?);
                }
            }
        }
        for edge in lists("edge") {
            for key in ["source", "target", "weight"] {
                if edge
                    .iter()
                    .any(|(name, value)| *name == key && !matches!(value, Value::Number(_)))
                {
                    return Err(IoError::Import(format!("invalid type for GML edge {key}")));
                }
            }
            let endpoint = |key| vertices.get(&number(edge, key)?.parse::<i64>().ok()?);
            let (Some(from), Some(to)) = (endpoint("source"), endpoint("target")) else {
                continue;
            };
            let edge_attributes = attributes(edge, &["id", "source", "target"], syntax);
            let inserted = callbacks::add_edge(
                graph,
                &mut self.edge_factory,
                from,
                to,
                &edge_attributes,
                "GML",
            )?;
            if graph.graph_type().weighted
                && let Some(weight) = number(edge, "weight")
            {
                graph.set_edge_weight(
                    &inserted,
                    weight
                        .parse()
                        .map_err(|_| IoError::Import("invalid GML edge weight".into()))?,
                )?;
            }
            if let Some(consumer) = self.edge_attribute_consumer.as_mut() {
                for (key, value) in &edge_attributes {
                    consumer(&inserted, key, value)?;
                }
            }
        }
        Ok(())
    }
}

impl<V: Clone, E> GmlImporter<V, E> {
    /// Adds the vertex `id` and reports its attributes.
    fn add_vertex<G: GraphMut<Vertex = V, Edge = E>>(
        &mut self,
        graph: &mut G,
        id: i64,
        attributes: &AttributeMap,
    ) -> Result<V> {
        let vertex = if let Some(factory) = self.vertex_factory.as_mut() {
            let vertex = factory(&id, attributes).map_err(IoError::Callback)?;
            if !graph.add_vertex(vertex.clone()) {
                return Err(IoError::Import(
                    "GML vertex factory produced duplicate".into(),
                ));
            }
            vertex
        } else {
            graph.add_new_vertex()?
        };
        if let Some(consumer) = self.vertex_attribute_consumer.as_mut() {
            consumer(&vertex, "ID", &Attribute::from(id))?;
            for (key, value) in attributes {
                consumer(&vertex, key, value)?;
            }
        }
        Ok(vertex)
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Options which modify GML export behavior.
pub enum GmlParameter {
    /// Export edge labels from the edge attribute named `label`.
    ExportEdgeLabels,
    /// Export weights of weighted-graph edges under the key `weight`.
    ExportEdgeWeights,
    /// Export all custom edge attributes supplied by the edge provider.
    ///
    /// The keys `id`, `source`, and `target` are reserved. Special label and
    /// weight handling takes precedence when enabled.
    ExportCustomEdgeAttributes,
    /// Export vertex labels from the vertex attribute named `label`.
    ExportVertexLabels,
    /// Export all custom vertex attributes supplied by the vertex provider.
    ///
    /// The key `id` is reserved, and special label handling takes precedence
    /// when enabled.
    ExportCustomVertexAttributes,
    /// Export a `graphics` attribute block for each vertex.
    ExportCustomVertexGraphicsAttributes,
    /// Escape newlines, carriage returns and tabs in strings as `\n`, `\r` and `\t`.
    ///
    /// Quotes and backslashes are always escaped, as `\"` and `\\`, because a string that contains
    /// them could not be read back otherwise. Characters outside ASCII are written as UTF-8.
    EscapeStringsAsJava,
}

type GraphicsAttributeProvider<V> = Box<dyn Fn(&V) -> AttributeMap>;

/// Exports a graph in Graph Modelling Language (GML).
///
/// Vertices receive sequential integer identifiers from 1 unless
/// [`with_vertex_id_provider`](Self::with_vertex_id_provider) supplies others. Labels, weights,
/// custom attributes, and vertex graphics blocks are opt-in through [`GmlParameter`].
///
/// What cannot be written as valid GML is an [`IoError::Export`]: vertex and edge identifiers that
/// are not integers, repeated vertex identifiers, attribute names that are not GML keys (letters,
/// digits and `_`), and weights and numeric attributes that are infinite or NaN.
pub struct GmlExporter<V, E> {
    base: BaseExporter<V, E>,
    parameters: HashSet<GmlParameter>,
    vertex_graphics_attribute_provider: Option<GraphicsAttributeProvider<V>>,
}

impl<V, E> GmlExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    /// Creates an exporter with sequential integer vertex identifiers.
    pub fn new() -> Self {
        let mut ids = IntegerIdProvider::new();
        Self::with_vertex_id_provider(move |vertex| ids.id(vertex))
    }

    /// Creates an exporter using `provider` to generate vertex identifiers.
    ///
    /// GML identifiers are integers: the export fails with [`IoError::Export`] when an identifier
    /// is not a decimal `i64` or when two vertices have the same one. The vertices are checked
    /// before anything is written. JGraphT itself reads only 32-bit identifiers.
    ///
    /// ```
    /// use jgrapht::{DefaultEdge, DiGraph, GraphMut};
    /// use jgrapht_io::GraphExporter;
    /// use jgrapht_io::gml::GmlExporter;
    ///
    /// let mut graph = DiGraph::<i64>::simple();
    /// graph.add_vertex(42);
    /// let mut exporter =
    ///     GmlExporter::<i64, DefaultEdge>::with_vertex_id_provider(|v| v.to_string());
    /// assert!(exporter.export_to_string(&graph)?.contains("id 42"));
    /// # Ok::<(), jgrapht_io::IoError>(())
    /// ```
    pub fn with_vertex_id_provider(provider: impl FnMut(&V) -> String + 'static) -> Self {
        Self {
            base: BaseExporter::new(provider),
            parameters: HashSet::new(),
            vertex_graphics_attribute_provider: None,
        }
    }

    /// Enables or disables edge-weight export.
    ///
    /// This is a convenience wrapper for [`GmlParameter::ExportEdgeWeights`].
    pub fn set_export_edge_weights(&mut self, enabled: bool) {
        self.set_parameter(GmlParameter::ExportEdgeWeights, enabled);
    }

    /// Enables or disables an export option.
    pub fn set_parameter(&mut self, parameter: GmlParameter, enabled: bool) {
        if enabled {
            self.parameters.insert(parameter);
        } else {
            self.parameters.remove(&parameter);
        }
    }

    /// Returns whether an export option is enabled.
    pub fn is_parameter(&self, parameter: GmlParameter) -> bool {
        self.parameters.contains(&parameter)
    }

    /// Sets the function that supplies an identifier for each edge; without it edges are written
    /// without one. Edge identifiers must be decimal integers.
    pub fn set_edge_id_provider(&mut self, provider: impl FnMut(&E) -> String + 'static) {
        self.base.set_edge_id_provider(provider);
    }

    /// Sets the function that supplies the attributes written for each vertex.
    pub fn set_vertex_attribute_provider(
        &mut self,
        provider: impl Fn(&V) -> AttributeMap + 'static,
    ) {
        self.base.set_vertex_attribute_provider(provider);
    }

    /// Sets the function that supplies the attributes written for each edge.
    pub fn set_edge_attribute_provider(&mut self, provider: impl Fn(&E) -> AttributeMap + 'static) {
        self.base.set_edge_attribute_provider(provider);
    }

    /// Sets the provider for attributes written inside each vertex's `graphics` block.
    pub fn set_vertex_graphics_attribute_provider(
        &mut self,
        provider: impl Fn(&V) -> AttributeMap + 'static,
    ) {
        self.vertex_graphics_attribute_provider = Some(Box::new(provider));
    }
}

impl<V, E> Default for GmlExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<V, E, G> GraphExporter<G> for GmlExporter<V, E>
where
    G: Graph<Vertex = V, Edge = E>,
    V: Clone + Eq + Hash + Display + 'static,
    E: Clone + Eq + Hash + Display,
{
    fn export_graph<W: Write>(&mut self, graph: &G, mut output: W) -> Result<()> {
        let mut ids = HashMap::new();
        let mut used = HashSet::new();
        for vertex in graph.vertices() {
            let vertex = vertex.borrow();
            let id = integer_id(&self.base.vertex_id(vertex)?, "vertex")?;
            if !used.insert(id) {
                return Err(IoError::Export(format!("duplicate GML vertex id {id}")));
            }
            ids.insert(vertex.clone(), id);
        }
        writeln!(
            output,
            "Creator \"JGraphT GML Exporter\"\nVersion 1\ngraph\n["
        )?;
        writeln!(
            output,
            "\tlabel \"\"\n\tdirected {}",
            usize::from(graph.graph_type().directed)
        )?;
        for vertex in graph.vertices() {
            let vertex = vertex.borrow();
            let id = ids.get(vertex).ok_or_else(|| {
                IoError::Export("the vertices of the graph changed during the export".into())
            })?;
            writeln!(output, "\tnode\n\t[\n\t\tid {id}")?;
            let vertex_attributes = self.base.vertex_attributes(vertex).unwrap_or_default();
            if self.is_parameter(GmlParameter::ExportVertexLabels) {
                let label = vertex_attributes
                    .get("label")
                    .map_or_else(|| vertex.to_string(), |value| value.value().to_owned());
                writeln!(output, "\t\tlabel {}", self.quoted(&label))?;
            }
            if self.is_parameter(GmlParameter::ExportCustomVertexAttributes) {
                for (key, value) in &vertex_attributes {
                    if key == "id" {
                        return Err(IoError::Export("GML vertex key id is reserved".into()));
                    }
                    if key == "label" && self.is_parameter(GmlParameter::ExportVertexLabels) {
                        continue;
                    }
                    self.write_attribute(&mut output, "\t\t", key, value)?;
                }
            }
            if self.is_parameter(GmlParameter::ExportCustomVertexGraphicsAttributes)
                && let Some(provider) = &self.vertex_graphics_attribute_provider
            {
                writeln!(output, "\t\tgraphics\n\t\t[")?;
                for (key, value) in provider(vertex) {
                    if key == "id" {
                        return Err(IoError::Export("GML graphics key id is reserved".into()));
                    }
                    self.write_attribute(&mut output, "\t\t\t", &key, &value)?;
                }
                writeln!(output, "\t\t]")?;
            }
            writeln!(output, "\t]")?;
        }
        for edge in graph.edges() {
            let edge = edge.borrow();
            let (source, target) = crate::exporter::edge_endpoints(graph, edge)?;
            writeln!(output, "\tedge\n\t[")?;
            if let Some(id) = self.base.edge_id(edge) {
                writeln!(output, "\t\tid {}", integer_id(&id, "edge")?)?;
            }
            writeln!(
                output,
                "\t\tsource {}\n\t\ttarget {}",
                ids.get(source)
                    .ok_or_else(crate::exporter::missing_endpoint)?,
                ids.get(target)
                    .ok_or_else(crate::exporter::missing_endpoint)?
            )?;
            let edge_attributes = self.base.edge_attributes(edge).unwrap_or_default();
            let writes_weight =
                self.is_parameter(GmlParameter::ExportEdgeWeights) && graph.graph_type().weighted;
            if self.is_parameter(GmlParameter::ExportEdgeLabels) {
                let label = edge_attributes.get("label").map_or_else(
                    || format!("({source} : {target})"),
                    |value| value.value().to_owned(),
                );
                self.write_attribute(&mut output, "\t\t", "label", &Attribute::from(label))?;
            }
            if writes_weight {
                writeln!(
                    output,
                    "\t\tweight {}",
                    finite(crate::exporter::edge_weight(graph, edge)?)?
                )?;
            }
            if self.is_parameter(GmlParameter::ExportCustomEdgeAttributes) {
                for (key, value) in &edge_attributes {
                    if matches!(key.as_str(), "id" | "source" | "target") {
                        return Err(IoError::Export(format!("GML edge key {key} is reserved")));
                    }
                    if (key == "label" && self.is_parameter(GmlParameter::ExportEdgeLabels))
                        || (key == "weight" && writes_weight)
                    {
                        continue;
                    }
                    self.write_attribute(&mut output, "\t\t", key, value)?;
                }
            }
            writeln!(output, "\t]")?;
        }
        writeln!(output, "]")?;
        Ok(())
    }
}

/// Parses an identifier, which GML requires to be an integer.
fn integer_id(id: &str, element: &str) -> Result<i64> {
    id.parse()
        .map_err(|_| IoError::Export(format!("GML {element} id {id:?} is not an integer")))
}

/// Formats a number; GML has no notation for infinity and NaN.
fn finite(value: f64) -> Result<String> {
    if value.is_finite() {
        Ok(format_f64(value))
    } else {
        Err(IoError::Export(
            "Infinity and NaN are not allowed in GML".into(),
        ))
    }
}

impl<V, E> GmlExporter<V, E> {
    fn quoted(&self, value: &str) -> String {
        let all = self.parameters.contains(&GmlParameter::EscapeStringsAsJava);
        let mut escaped = String::new();
        for ch in value.chars() {
            match ch {
                '\\' => escaped.push_str("\\\\"),
                '"' => escaped.push_str("\\\""),
                '\n' if all => escaped.push_str("\\n"),
                '\r' if all => escaped.push_str("\\r"),
                '\t' if all => escaped.push_str("\\t"),
                _ => escaped.push(ch),
            }
        }
        format!("\"{escaped}\"")
    }

    fn write_attribute<W: Write>(
        &self,
        mut output: W,
        prefix: &str,
        key: &str,
        attribute: &Attribute,
    ) -> Result<()> {
        if key.is_empty() || !key.as_bytes().iter().all(is_identifier_byte) {
            return Err(IoError::Export(format!("invalid GML key {key:?}")));
        }
        match attribute.attribute_type() {
            AttributeType::Int | AttributeType::Long => {
                let value = attribute
                    .value()
                    .parse::<i64>()
                    .map_err(|_| IoError::Export("invalid integer GML attribute".into()))?;
                writeln!(output, "{prefix}{key} {value}")?;
            }
            AttributeType::Float | AttributeType::Double => {
                let value = attribute
                    .value()
                    .parse::<f64>()
                    .map_err(|_| IoError::Export("invalid numeric GML attribute".into()))?;
                writeln!(output, "{prefix}{key} {}", finite(value)?)?;
            }
            _ => writeln!(output, "{prefix}{key} {}", self.quoted(attribute.value()))?,
        }
        Ok(())
    }
}
