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

//! JGraphT's JSON graph interchange format.
//!
//! A graph is represented by a root object containing a `nodes` array and an
//! `edges` array. Node objects have an `id`; edge objects have `source` and
//! `target` identifiers. Additional members become typed attributes.

#![deny(missing_docs)]

use crate::callbacks::{
    self, EdgeFactory, ElementAttributeConsumer, GraphAttributeConsumer, VertexFactory,
};
use crate::exporter::format_f64;
use crate::parsing::{parse_error, too_deep};
use crate::{
    Attribute, AttributeMap, AttributeType, BaseExporter, CallbackError, EventDrivenImporter,
    GraphExporter, GraphImporter, ImportEvent, IntegerIdProvider, IoError, MAX_NESTING_DEPTH,
    Result,
};
use indexmap::IndexMap;
use jgrapht::{Graph, GraphMut};
use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;
use std::io::{Read, Write};

#[derive(Debug, Clone)]
enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(IndexMap<String, Value>),
}

impl Value {
    fn compact(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(value) => value.to_string(),
            Self::Number(value) => value.clone(),
            Self::String(value) => quote(value),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(Self::compact)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Object(values) => format!(
                "{{{}}}",
                values
                    .iter()
                    .map(|(key, value)| format!("{}:{}", quote(key), value.compact()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }

    fn identifier(&self) -> Result<String> {
        match self {
            Self::String(value) => Ok(value.clone()),
            Self::Number(value) if !value.contains(['.', 'e', 'E']) => value
                .parse::<i64>()
                .map(|value| value.to_string())
                .map_err(|_| IoError::Import("JSON identifier is outside the i64 range".into())),
            _ => Err(IoError::Import(
                "JSON identifier must be a string or integer".into(),
            )),
        }
    }

    fn attribute(&self) -> Attribute {
        match self {
            Self::Null => Attribute::null(),
            Self::Bool(value) => Attribute::from(*value),
            Self::String(value) => Attribute::from(value.clone()),
            Self::Number(value) => {
                if value.parse::<i32>().is_ok() {
                    Attribute::new(value, AttributeType::Int)
                } else if value.parse::<i64>().is_ok() {
                    Attribute::new(value, AttributeType::Long)
                } else {
                    Attribute::new(value, AttributeType::Double)
                }
            }
            Self::Array(_) | Self::Object(_) => {
                Attribute::new(self.compact(), AttributeType::Unknown)
            }
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    position: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            text: input,
            bytes: input.as_bytes(),
            position: 0,
            depth: 0,
        }
    }

    fn parse(mut self) -> Result<Value> {
        let value = self.value()?;
        self.whitespace();
        if self.position != self.bytes.len() {
            return self.error("unexpected trailing input");
        }
        Ok(value)
    }

    fn error<T>(&self, message: &str) -> Result<T> {
        self.error_at(self.position, message)
    }

    fn error_at<T>(&self, offset: usize, message: &str) -> Result<T> {
        Err(parse_error("JSON", self.text, offset, message))
    }

    /// Reads a nested value with `read`, unless it is nested too deeply.
    fn nested(&mut self, read: fn(&mut Self) -> Result<Value>) -> Result<Value> {
        if self.depth == MAX_NESTING_DEPTH {
            return Err(too_deep("JSON", self.text, self.position));
        }
        self.depth += 1;
        let value = read(self)?;
        self.depth -= 1;
        Ok(value)
    }

    fn whitespace(&mut self) {
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.position += 1;
        }
    }

    fn consume(&mut self, expected: u8) -> Result<()> {
        self.whitespace();
        if self.bytes.get(self.position) == Some(&expected) {
            self.position += 1;
            Ok(())
        } else {
            self.error(&format!("expected {:?}", expected as char))
        }
    }

    fn value(&mut self) -> Result<Value> {
        self.whitespace();
        match self.bytes.get(self.position).copied() {
            Some(b'"') => self.string().map(Value::String),
            Some(b'{') => self.nested(Self::object),
            Some(b'[') => self.nested(Self::array),
            Some(b't') => self.literal(b"true", Value::Bool(true)),
            Some(b'f') => self.literal(b"false", Value::Bool(false)),
            Some(b'n') => self.literal(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number().map(Value::Number),
            Some(_) => self.error("expected a JSON value"),
            None => self.error("unexpected end of input"),
        }
    }

    fn literal(&mut self, text: &[u8], value: Value) -> Result<Value> {
        if self.bytes.get(self.position..self.position + text.len()) == Some(text) {
            self.position += text.len();
            Ok(value)
        } else {
            self.error("invalid literal")
        }
    }

    fn string(&mut self) -> Result<String> {
        let open = self.position;
        self.consume(b'"')?;
        let mut output = String::new();
        loop {
            let start = self.position;
            // Everything up to the next quote, escape or control character is copied as it is.
            while self
                .bytes
                .get(self.position)
                .is_some_and(|byte| !matches!(byte, b'"' | b'\\' | 0..=31))
            {
                self.position += 1;
            }
            output.push_str(&self.text[start..self.position]);
            match self.bytes.get(self.position) {
                Some(b'"') => {
                    self.position += 1;
                    return Ok(output);
                }
                Some(b'\\') => output.push(self.escape()?),
                Some(_) => return self.error("control character in string"),
                None => return self.error_at(open, "unterminated string"),
            }
        }
    }

    /// Reads an escape; errors point at its backslash.
    fn escape(&mut self) -> Result<char> {
        let start = self.position;
        let Some(escape) = self.bytes.get(start + 1) else {
            return self.error_at(start, "string ends after an escape character");
        };
        self.position += 2;
        Ok(match escape {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{0008}',
            b'f' => '\u{000c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let mut code = self.hex4(start)?;
                if (0xd800..=0xdbff).contains(&code) {
                    if self.bytes.get(self.position..self.position + 2) != Some(b"\\u") {
                        return self.error_at(start, "high surrogate without low surrogate");
                    }
                    self.position += 2;
                    let low = self.hex4(start)?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return self.error_at(start, "invalid low surrogate");
                    }
                    code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                }
                match char::from_u32(code) {
                    Some(character) => character,
                    None => return self.error_at(start, "low surrogate without high surrogate"),
                }
            }
            _ => return self.error_at(start, "invalid string escape"),
        })
    }

    fn hex4(&mut self, escape_start: usize) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .bytes
                .get(self.position)
                .and_then(|byte| char::from(*byte).to_digit(16));
            let Some(digit) = digit else {
                return self.error_at(escape_start, "invalid Unicode escape");
            };
            value = value * 16 + digit;
            self.position += 1;
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<String> {
        let start = self.position;
        if self.bytes.get(self.position) == Some(&b'-') {
            self.position += 1;
        }
        match self.bytes.get(self.position) {
            Some(b'0') => self.position += 1,
            Some(b'1'..=b'9') => {
                self.position += 1;
                while self
                    .bytes
                    .get(self.position)
                    .is_some_and(u8::is_ascii_digit)
                {
                    self.position += 1;
                }
            }
            _ => return self.error("invalid number"),
        }
        if self.bytes.get(self.position) == Some(&b'.') {
            self.position += 1;
            let digits = self.position;
            while self
                .bytes
                .get(self.position)
                .is_some_and(u8::is_ascii_digit)
            {
                self.position += 1;
            }
            if digits == self.position {
                return self.error("fraction requires digits");
            }
        }
        if matches!(self.bytes.get(self.position), Some(b'e' | b'E')) {
            self.position += 1;
            if matches!(self.bytes.get(self.position), Some(b'+' | b'-')) {
                self.position += 1;
            }
            let digits = self.position;
            while self
                .bytes
                .get(self.position)
                .is_some_and(u8::is_ascii_digit)
            {
                self.position += 1;
            }
            if digits == self.position {
                return self.error("exponent requires digits");
            }
        }
        Ok(self.text[start..self.position].to_owned())
    }

    fn array(&mut self) -> Result<Value> {
        self.consume(b'[')?;
        let mut values = Vec::new();
        self.whitespace();
        if self.bytes.get(self.position) == Some(&b']') {
            self.position += 1;
            return Ok(Value::Array(values));
        }
        loop {
            values.push(self.value()?);
            self.whitespace();
            match self.bytes.get(self.position) {
                Some(b',') => self.position += 1,
                Some(b']') => {
                    self.position += 1;
                    return Ok(Value::Array(values));
                }
                _ => return self.error("expected ',' or ']'"),
            }
        }
    }

    fn object(&mut self) -> Result<Value> {
        self.consume(b'{')?;
        let mut values = IndexMap::new();
        self.whitespace();
        if self.bytes.get(self.position) == Some(&b'}') {
            self.position += 1;
            return Ok(Value::Object(values));
        }
        loop {
            self.whitespace();
            if self.bytes.get(self.position) != Some(&b'"') {
                return self.error("object key must be a string");
            }
            let key = self.string()?;
            self.consume(b':')?;
            values.insert(key, self.value()?);
            self.whitespace();
            match self.bytes.get(self.position) {
                Some(b',') => self.position += 1,
                Some(b'}') => {
                    self.position += 1;
                    return Ok(Value::Object(values));
                }
                _ => return self.error("expected ',' or '}'"),
            }
        }
    }
}

fn quote(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch < '\u{0020}' => output.push_str(&format!("\\u{:04x}", ch as u32)),
            _ => output.push(ch),
        }
    }
    output.push('"');
    output
}

fn object_attributes(object: &IndexMap<String, Value>, forbidden: &[&str]) -> AttributeMap {
    object
        .iter()
        .filter(|(key, _)| !forbidden.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.attribute()))
        .collect()
}

/// An imported JSON edge: `(source_id, target_id, weight)`.
pub type JsonEdge = (String, String, f64);

/// Imports a JSON graph as vertices and edges with attribute maps.
///
/// Node identifiers may be strings or integers. Nodes without an `id` receive
/// generated singleton identifiers. Arrays and objects nested inside node or
/// edge attributes are retained as compact JSON strings. Edges without a
/// numeric `weight` attribute receive weight `1.0`.
///
/// Values may be nested [`MAX_NESTING_DEPTH`] levels deep. Syntax errors are
/// [`IoError::Import`] with a message that starts with `JSON line L, column C:`.
pub struct JsonEventDrivenImporter {
    vertices_collection: String,
    edges_collection: String,
}

impl Default for JsonEventDrivenImporter {
    fn default() -> Self {
        Self {
            vertices_collection: "nodes".into(),
            edges_collection: "edges".into(),
        }
    }
}

impl JsonEventDrivenImporter {
    /// Creates an importer using `nodes` and `edges` as collection names.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the root-object member containing the vertex array.
    pub fn set_vertices_collection_name(&mut self, name: impl Into<String>) {
        self.vertices_collection = name.into();
    }

    /// Sets the root-object member containing the edge array.
    pub fn set_edges_collection_name(&mut self, name: impl Into<String>) {
        self.edges_collection = name.into();
    }

    /// Parses `input` and passes the graph attributes, the nodes and the edges to `emit`.
    fn read<R, F>(&self, mut input: R, mut emit: F) -> Result<()>
    where
        R: Read,
        F: FnMut(Item) -> Result<()>,
    {
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        let Value::Object(root) = Parser::new(&text).parse()? else {
            return Err(IoError::Import("JSON graph root must be an object".into()));
        };
        emit(Item::Graph(object_attributes(
            &root,
            &[&self.vertices_collection, &self.edges_collection],
        )))?;
        let nodes = root.get(&self.vertices_collection).ok_or_else(|| {
            IoError::Import(format!(
                "JSON graph has no {:?} collection",
                self.vertices_collection
            ))
        })?;
        let Value::Array(nodes) = nodes else {
            return Err(IoError::Import(
                "JSON node collection must be an array".into(),
            ));
        };
        let mut singleton = 0usize;
        for node in nodes {
            let Value::Object(node) = node else {
                return Err(IoError::Import("JSON node must be an object".into()));
            };
            let id = if let Some(id) = node.get("id") {
                id.identifier()?
            } else {
                let id = format!("Singleton_{singleton}");
                singleton += 1;
                id
            };
            emit(Item::Node(id, object_attributes(node, &["id"])))?;
        }
        let edges = root.get(&self.edges_collection).ok_or_else(|| {
            IoError::Import(format!(
                "JSON graph has no {:?} collection",
                self.edges_collection
            ))
        })?;
        let edges = match edges {
            Value::Array(edges) => edges.as_slice(),
            Value::Null => &[],
            _ => {
                return Err(IoError::Import(
                    "JSON edge collection must be an array or null".into(),
                ));
            }
        };
        for edge in edges {
            let Value::Object(edge) = edge else {
                return Err(IoError::Import("JSON edge must be an object".into()));
            };
            let source = edge
                .get("source")
                .ok_or_else(|| IoError::Import("JSON edge is missing source".into()))?
                .identifier()?;
            let target = edge
                .get("target")
                .ok_or_else(|| IoError::Import("JSON edge is missing target".into()))?
                .identifier()?;
            let attributes = object_attributes(edge, &["id", "source", "target"]);
            let weight = attributes
                .get("weight")
                .filter(|value| {
                    matches!(
                        value.attribute_type(),
                        AttributeType::Int
                            | AttributeType::Long
                            | AttributeType::Float
                            | AttributeType::Double
                    )
                })
                .and_then(|value| value.value().parse().ok())
                .unwrap_or(1.0);
            emit(Item::Edge {
                id: edge.get("id").map(Value::attribute),
                edge: (source, target, weight),
                attributes,
            })?;
        }
        Ok(())
    }
}

/// A part of a JSON graph.
enum Item {
    /// The members of the root object other than the two collections; always the first item.
    Graph(AttributeMap),
    Node(String, AttributeMap),
    Edge {
        id: Option<Attribute>,
        edge: JsonEdge,
        attributes: AttributeMap,
    },
}

impl EventDrivenImporter for JsonEventDrivenImporter {
    type Vertex = String;
    type Edge = JsonEdge;

    fn import_events<R, F>(&mut self, input: R, mut emit: F) -> Result<()>
    where
        R: Read,
        F: FnMut(ImportEvent<Self::Vertex, Self::Edge>) -> Result<()>,
    {
        self.read(input, |item| {
            emit(match item {
                Item::Graph(_) => ImportEvent::Start,
                Item::Node(id, attributes) => ImportEvent::VertexWithAttributes(id, attributes),
                Item::Edge {
                    edge, attributes, ..
                } => ImportEvent::EdgeWithAttributes(edge, attributes),
            })
        })?;
        emit(ImportEvent::End)
    }
}

/// Imports a graph from JGraphT's JSON interchange format.
///
/// The destination graph must support the features present in the input, such
/// as loops and parallel edges. Vertices and edges are created through the
/// destination graph's suppliers unless custom factories are configured. A
/// numeric edge `weight` is applied when the destination graph is weighted.
///
/// Attribute consumers receive the members of the root object, of each node and
/// of each edge. Identifiers of nodes, and of edges that have one, are reported
/// as the attribute `ID`.
pub struct JsonImporter<V, E> {
    parser: JsonEventDrivenImporter,
    vertex_factory: Option<VertexFactory<V>>,
    edge_factory: Option<EdgeFactory<E>>,
    graph_attribute_consumer: Option<GraphAttributeConsumer>,
    vertex_attribute_consumer: Option<ElementAttributeConsumer<V>>,
    edge_attribute_consumer: Option<ElementAttributeConsumer<E>>,
}

impl<V, E> Default for JsonImporter<V, E> {
    fn default() -> Self {
        Self {
            parser: JsonEventDrivenImporter::new(),
            vertex_factory: None,
            edge_factory: None,
            graph_attribute_consumer: None,
            vertex_attribute_consumer: None,
            edge_attribute_consumer: None,
        }
    }
}

impl<V, E> JsonImporter<V, E> {
    /// Creates an importer using the default collection names and graph suppliers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a factory which creates vertices from their JSON identifiers.
    pub fn set_vertex_factory(&mut self, mut factory: impl FnMut(&str) -> V + 'static) {
        self.vertex_factory = Some(Box::new(move |id, _| Ok(factory(id))));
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
        mut factory: impl FnMut(&str) -> std::result::Result<V, crate::CallbackError> + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, _| factory(id)));
    }

    /// Sets a factory which creates vertices from identifiers and attributes.
    ///
    /// The supplied map contains every member of the node object except `id`.
    pub fn set_vertex_with_attributes_factory(
        &mut self,
        mut factory: impl FnMut(&str, &AttributeMap) -> V + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, attributes| Ok(factory(id, attributes))));
    }

    /// Like [`set_vertex_with_attributes_factory`](Self::set_vertex_with_attributes_factory) for a
    /// factory that can fail, for example because an attribute is missing or invalid. Its error
    /// stops the import and is returned as [`IoError::Callback`] with the factory's error as the
    /// source.
    pub fn try_set_vertex_with_attributes_factory(
        &mut self,
        factory: impl FnMut(&str, &AttributeMap) -> Result<V, CallbackError> + 'static,
    ) {
        self.vertex_factory = Some(Box::new(factory));
    }

    /// Sets a factory which creates edges from their JSON attributes.
    ///
    /// The supplied map excludes the reserved members `id`, `source`, and
    /// `target`.
    pub fn set_edge_with_attributes_factory(
        &mut self,
        mut factory: impl FnMut(&AttributeMap) -> E + 'static,
    ) {
        self.edge_factory = Some(Box::new(move |attributes| Ok(factory(attributes))));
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

    /// Sets the consumer notified for every graph attribute: the members of the root object other
    /// than the two collections, such as `creator`.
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
    /// The consumer also receives each node identifier under the attribute name `ID`. An error
    /// returned by the consumer stops the import and is returned unchanged.
    pub fn set_vertex_attribute_consumer(
        &mut self,
        consumer: impl FnMut(&V, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.vertex_attribute_consumer = Some(Box::new(consumer));
    }

    /// Sets the consumer notified for every edge attribute.
    ///
    /// The consumer also receives the `id` of an edge that has one under the attribute name `ID`.
    /// An error returned by the consumer stops the import and is returned unchanged.
    pub fn set_edge_attribute_consumer(
        &mut self,
        consumer: impl FnMut(&E, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.edge_attribute_consumer = Some(Box::new(consumer));
    }

    /// Sets the root-object member containing the vertex array.
    pub fn set_vertices_collection_name(&mut self, name: impl Into<String>) {
        self.parser.set_vertices_collection_name(name);
    }

    /// Sets the root-object member containing the edge array.
    pub fn set_edges_collection_name(&mut self, name: impl Into<String>) {
        self.parser.set_edges_collection_name(name);
    }
}

impl<V, E, G> GraphImporter<G> for JsonImporter<V, E>
where
    G: GraphMut<Vertex = V, Edge = E>,
    V: Clone,
    E: Clone,
{
    fn import_graph<R: Read>(&mut self, graph: &mut G, input: R) -> Result<()> {
        let Self {
            parser,
            vertex_factory,
            edge_factory,
            graph_attribute_consumer,
            vertex_attribute_consumer,
            edge_attribute_consumer,
        } = self;
        let mut vertices = HashMap::<String, V>::new();
        parser.read(input, |item| {
            match item {
                Item::Graph(attributes) => {
                    if let Some(consumer) = graph_attribute_consumer {
                        for (name, value) in &attributes {
                            consumer(name, value)?;
                        }
                    }
                }
                Item::Node(id, attributes) => {
                    if vertices.contains_key(&id) {
                        return Err(IoError::Import(format!("duplicate JSON node id {id:?}")));
                    }
                    let vertex = if let Some(factory) = vertex_factory {
                        let vertex = factory(&id, &attributes).map_err(IoError::Callback)?;
                        if !graph.add_vertex(vertex.clone()) {
                            return Err(IoError::Import(format!(
                                "vertex factory produced a duplicate for JSON id {id:?}"
                            )));
                        }
                        vertex
                    } else {
                        graph.add_new_vertex()?
                    };
                    if let Some(consumer) = vertex_attribute_consumer {
                        consumer(&vertex, "ID", &Attribute::from(id.as_str()))?;
                        for (name, value) in &attributes {
                            consumer(&vertex, name, value)?;
                        }
                    }
                    vertices.insert(id, vertex);
                }
                Item::Edge {
                    id,
                    edge: (source, target, weight),
                    attributes,
                } => {
                    let from = vertices.get(&source).ok_or_else(|| {
                        IoError::Import(format!("JSON source node {source:?} does not exist"))
                    })?;
                    let to = vertices.get(&target).ok_or_else(|| {
                        IoError::Import(format!("JSON target node {target:?} does not exist"))
                    })?;
                    let edge =
                        callbacks::add_edge(graph, edge_factory, from, to, &attributes, "JSON")?;
                    if graph.graph_type().weighted {
                        graph.set_edge_weight(&edge, weight)?;
                    }
                    if let Some(consumer) = edge_attribute_consumer {
                        if let Some(id) = &id {
                            consumer(&edge, "ID", id)?;
                        }
                        for (name, value) in &attributes {
                            consumer(&edge, name, value)?;
                        }
                    }
                }
            }
            Ok(())
        })
    }
}

/// Exports a graph using JGraphT's JSON interchange format.
///
/// The output root contains `creator` and `version` metadata plus configurable
/// vertex and edge collections. Vertices receive sequential integer-string
/// identifiers by default. Attribute providers may emit booleans, numbers,
/// nulls, and string values; non-finite floating-point values are rejected.
pub struct JsonExporter<V, E> {
    base: BaseExporter<V, E>,
    vertices_collection: String,
    edges_collection: String,
}

impl<V, E> JsonExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    /// Creates an exporter with sequential integer vertex identifiers.
    pub fn new() -> Self {
        let mut ids = IntegerIdProvider::new();
        Self::with_vertex_id_provider(move |vertex| ids.id(vertex))
    }

    /// Creates an exporter using `provider` to generate vertex identifiers.
    pub fn with_vertex_id_provider(provider: impl FnMut(&V) -> String + 'static) -> Self {
        Self {
            base: BaseExporter::new(provider),
            vertices_collection: "nodes".into(),
            edges_collection: "edges".into(),
        }
    }

    /// Sets the function that supplies an identifier for each edge; without it edges are written without one.
    pub fn set_edge_id_provider(&mut self, provider: impl FnMut(&E) -> String + 'static) {
        self.base.set_edge_id_provider(provider);
    }

    /// Sets the provider of vertex attributes.
    ///
    /// An attribute named `id` is ignored because the key is reserved.
    pub fn set_vertex_attribute_provider(
        &mut self,
        provider: impl Fn(&V) -> AttributeMap + 'static,
    ) {
        self.base.set_vertex_attribute_provider(provider);
    }

    /// Sets the provider of edge attributes.
    ///
    /// Attributes named `id`, `source`, or `target` are ignored because those
    /// keys are reserved.
    pub fn set_edge_attribute_provider(&mut self, provider: impl Fn(&E) -> AttributeMap + 'static) {
        self.base.set_edge_attribute_provider(provider);
    }

    /// Sets the root-object member used for the vertex array.
    pub fn set_vertices_collection_name(&mut self, name: impl Into<String>) {
        self.vertices_collection = name.into();
    }

    /// Sets the root-object member used for the edge array.
    pub fn set_edges_collection_name(&mut self, name: impl Into<String>) {
        self.edges_collection = name.into();
    }
}

impl<V, E> Default for JsonExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

fn write_attribute<W: Write>(mut output: W, attribute: &Attribute) -> Result<()> {
    match attribute.attribute_type() {
        AttributeType::Boolean => {
            let value = match attribute.value().to_ascii_lowercase().as_str() {
                "true" | "1" => "true",
                "false" | "0" => "false",
                _ => return Err(IoError::Export("invalid boolean JSON attribute".into())),
            };
            output.write_all(value.as_bytes())?;
        }
        AttributeType::Int | AttributeType::Long => {
            let value = attribute
                .value()
                .parse::<i64>()
                .map_err(|_| IoError::Export("invalid integer JSON attribute".into()))?;
            write!(output, "{value}")?;
        }
        AttributeType::Float | AttributeType::Double => {
            let value = attribute
                .value()
                .parse::<f64>()
                .map_err(|_| IoError::Export("invalid numeric JSON attribute".into()))?;
            if !value.is_finite() {
                return Err(IoError::Export(
                    "Infinity and NaN are not allowed in JSON".into(),
                ));
            }
            write!(output, "{}", format_f64(value))?;
        }
        AttributeType::Null => output.write_all(b"null")?,
        _ => write!(output, "{}", quote(attribute.value()))?,
    }
    Ok(())
}

impl<V, E, G> GraphExporter<G> for JsonExporter<V, E>
where
    G: Graph<Vertex = V, Edge = E>,
    V: Clone + Eq + Hash + 'static,
    E: Clone + Eq + Hash,
{
    fn export_graph<W: Write>(&mut self, graph: &G, mut output: W) -> Result<()> {
        let names = [&self.vertices_collection, &self.edges_collection];
        if names[0] == names[1]
            || names
                .iter()
                .any(|n| matches!(n.as_str(), "creator" | "version"))
        {
            return Err(IoError::Export(
                "the names of the JSON collections must differ from each other, creator and version"
                    .into(),
            ));
        }
        let ids = crate::exporter::vertex_ids(&mut self.base, graph)?;
        write!(
            output,
            "{{\"creator\":\"JGraphT JSON Exporter\",\"version\":\"1\",{}:[",
            quote(&self.vertices_collection)
        )?;
        for (index, (vertex, id)) in ids.iter().enumerate() {
            if index > 0 {
                output.write_all(b",")?;
            }
            write!(output, "{{\"id\":{}", quote(id))?;
            if let Some(attributes) = self.base.vertex_attributes(vertex) {
                for (key, attribute) in attributes {
                    if key == "id" {
                        continue;
                    }
                    write!(output, ",{}:", quote(&key))?;
                    write_attribute(&mut output, &attribute)?;
                }
            }
            output.write_all(b"}")?;
        }
        write!(output, "],{}:[", quote(&self.edges_collection))?;
        for (index, edge) in graph.edges().enumerate() {
            let edge = edge.borrow();
            if index > 0 {
                output.write_all(b",")?;
            }
            let (source, target) = crate::exporter::endpoint_ids(graph, edge, &ids)?;
            output.write_all(b"{")?;
            if let Some(id) = self.base.edge_id(edge) {
                write!(output, "\"id\":{},", quote(&id))?;
            }
            write!(
                output,
                "\"source\":{},\"target\":{}",
                quote(source),
                quote(target)
            )?;
            if let Some(attributes) = self.base.edge_attributes(edge) {
                for (key, attribute) in attributes {
                    if matches!(key.as_str(), "id" | "source" | "target") {
                        continue;
                    }
                    write!(output, ",{}:", quote(&key))?;
                    write_attribute(&mut output, &attribute)?;
                }
            }
            output.write_all(b"}")?;
        }
        output.write_all(b"]}")?;
        Ok(())
    }
}
