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

//! Graphviz DOT import and export.
//!
//! DOT is Graphviz's textual graph-description language. This module supports
//! directed and undirected graphs, scoped default attributes, edge chains,
//! subgraphs, quoted identifiers, and HTML identifiers.

#![deny(missing_docs)]

use crate::callbacks::{
    self, EdgeFactory, ElementAttributeConsumer, GraphAttributeConsumer, VertexFactory,
};
use crate::parsing::{parse_error, too_deep};
use crate::{
    Attribute, AttributeMap, AttributeType, BaseExporter, CallbackError, GraphExporter,
    GraphImporter, IntegerIdProvider, IoError, MAX_NESTING_DEPTH, Result,
};
use indexmap::{IndexMap, IndexSet};
use jgrapht::{DefaultEdge, Graph, GraphMut};
use std::borrow::{Borrow, Cow};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::io::{Read, Write};

#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// An unquoted identifier, which can also be a keyword.
    Word(String),
    /// A quoted identifier.
    Text(String),
    /// An HTML identifier, without its angle brackets.
    Html(String),
    Arrow,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Equal,
    Colon,
    Separator,
}

/// Reads a double-quoted string that starts at byte `start`.
///
/// Returns its value and the offset after the closing quote, or `None` when it is not terminated.
/// Backslashes are ordinary characters except directly before a quote: there, each pair stands
/// for one backslash, and an odd one makes the quote part of the string.
fn read_quoted(text: &str, start: usize) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut rest = start + 1;
    loop {
        let quote = rest + text[rest..].find('"')?;
        let part = &text[rest..quote];
        let content = part.trim_end_matches('\\');
        let backslashes = part.len() - content.len();
        value.push_str(content);
        value.push_str(&part[content.len()..content.len() + backslashes / 2]);
        rest = quote + 1;
        if backslashes.is_multiple_of(2) {
            return Some((value, rest));
        }
        value.push('"');
    }
}

/// Writes `value` as a double-quoted DOT identifier.
///
/// Use it to export vertices, graphs or subgraphs whose identifiers are not plain DOT names: the
/// exporter expects identifiers in DOT syntax. A `"` is written as `\"`, and the backslashes
/// directly before a `"` or at the end of the value are doubled, because a single one would escape
/// the quote. All other backslashes stay as they are, so the DOT escapes of labels (`\n`, `\l`,
/// `\N`, ...) keep their meaning. [`DotImporter`] reads back exactly `value`.
///
/// ```
/// use jgrapht_io::dot::quote_id;
///
/// assert_eq!(quote_id("Agios Nikolaos"), r#""Agios Nikolaos""#);
/// assert_eq!(quote_id(r#"say "hi"\n"#), r#""say \"hi\"\n""#);
/// assert_eq!(quote_id(r"C:\"), r#""C:\\""#);
/// ```
pub fn quote_id(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    let mut backslashes = 0;
    for character in value.chars() {
        if character == '"' {
            output.extend(std::iter::repeat_n('\\', backslashes + 1));
        }
        backslashes = if character == '\\' {
            backslashes + 1
        } else {
            0
        };
        output.push(character);
    }
    output.extend(std::iter::repeat_n('\\', backslashes));
    output.push('"');
    output
}

/// Splits DOT text into tokens.
struct Lexer<'a> {
    text: &'a str,
    position: usize,
}

impl Lexer<'_> {
    fn error(&self, offset: usize, message: impl std::fmt::Display) -> IoError {
        parse_error("DOT", self.text, offset, message)
    }

    /// Skips whitespace and comments.
    fn skip(&mut self) -> Result<()> {
        loop {
            let rest = &self.text[self.position..];
            let trimmed = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
            self.position += rest.len() - trimmed.len();
            if trimmed.starts_with('#') || trimmed.starts_with("//") {
                self.position += trimmed.find('\n').unwrap_or(trimmed.len());
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                let length = comment
                    .find("*/")
                    .ok_or_else(|| self.error(self.position, "unterminated comment"))?;
                self.position += length + 4;
            } else {
                return Ok(());
            }
        }
    }

    /// Returns the next token and the offset where it starts, or `None` at the end.
    fn next(&mut self) -> Result<Option<(Token, usize)>> {
        self.skip()?;
        let start = self.position;
        let bytes = self.text.as_bytes();
        let Some(&first) = bytes.get(start) else {
            return Ok(None);
        };
        let is_arrow = |i: usize| bytes[i] == b'-' && matches!(bytes.get(i + 1), Some(b'-' | b'>'));
        let (token, end) = match first {
            b'{' => (Token::LBrace, start + 1),
            b'}' => (Token::RBrace, start + 1),
            b'[' => (Token::LBracket, start + 1),
            b']' => (Token::RBracket, start + 1),
            b'=' => (Token::Equal, start + 1),
            b':' => (Token::Colon, start + 1),
            b';' | b',' => (Token::Separator, start + 1),
            b'-' if is_arrow(start) => (Token::Arrow, start + 2),
            b'"' => {
                let (value, end) = read_quoted(self.text, start)
                    .ok_or_else(|| self.error(start, "unterminated string"))?;
                (Token::Text(value), end)
            }
            b'<' => {
                let end = html_end(bytes, start)
                    .ok_or_else(|| self.error(start, "unterminated HTML identifier"))?;
                (Token::Html(self.text[start + 1..end - 1].to_owned()), end)
            }
            _ => {
                let end = (start..bytes.len())
                    .find(|&i| {
                        bytes[i].is_ascii_whitespace()
                            || b"{}[]=:;,<>\"".contains(&bytes[i])
                            || is_arrow(i)
                    })
                    .unwrap_or(bytes.len());
                let value = &self.text[start..end];
                if !is_valid_unquoted_id(value) {
                    let shown = if value.is_empty() { ">" } else { value };
                    return Err(self.error(start, format_args!("invalid identifier {shown:?}")));
                }
                (Token::Word(value.to_owned()), end)
            }
        };
        self.position = end;
        Ok(Some((token, start)))
    }
}

/// The offset after the `>` that closes the HTML identifier starting at `start`.
///
/// As in Graphviz, only the angle brackets count, also those inside quotes.
fn html_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, byte) in bytes.iter().enumerate().skip(start) {
        match byte {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether `value` is one complete HTML identifier, with its angle brackets.
fn is_html_id(value: &str) -> bool {
    value.starts_with('<') && html_end(value.as_bytes(), 0) == Some(value.len())
}

/// The declaration at the start of a DOT document; see [`read_header`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotHeader {
    /// Whether the document declares a `digraph` rather than a `graph`.
    pub directed: bool,
    /// Whether the document is `strict`, so that parallel edges count as one.
    pub strict: bool,
    /// The identifier of the graph, if it has one.
    pub graph_id: Option<String>,
}

/// Reads the declaration of a DOT document without reading its contents.
///
/// [`DotImporter`] fails when the direction of the document differs from that of the target graph.
/// Use this function to choose the graph type first.
///
/// ```
/// use jgrapht::{DiGraph, Graph, UGraph};
/// use jgrapht_io::GraphImporter;
/// use jgrapht_io::dot::{DotImporter, read_header};
///
/// let text = "digraph roads { a -> b }";
/// let mut importer = DotImporter::new();
/// importer.set_vertex_factory(|id| id.to_string());
/// let edges = if read_header(text)?.directed {
///     let mut graph = DiGraph::<String>::pseudo();
///     importer.import_str(&mut graph, text)?;
///     graph.edge_count()
/// } else {
///     let mut graph = UGraph::<String>::pseudo();
///     importer.import_str(&mut graph, text)?;
///     graph.edge_count()
/// };
/// assert_eq!(edges, 1);
/// # Ok::<(), jgrapht_io::IoError>(())
/// ```
///
/// # Errors
///
/// Returns [`IoError::Import`] when `input` does not start with a DOT declaration up to its `{`.
/// Errors in the rest of the document are not detected.
pub fn read_header(input: &str) -> Result<DotHeader> {
    Parser::new(input, true)?.header()
}

#[derive(Debug, Clone, Default)]
struct Scope {
    graph: AttributeMap,
    node: AttributeMap,
    edge: AttributeMap,
}

struct Parser<'a> {
    text: &'a str,
    /// Tokens and the offsets where they start.
    tokens: Vec<(Token, usize)>,
    position: usize,
    depth: usize,
    graph_attributes: AttributeMap,
    nodes: IndexMap<String, AttributeMap>,
    edges: Vec<(String, String, AttributeMap)>,
}

impl<'a> Parser<'a> {
    /// Splits `text` into tokens; with `header_only` just those up to the first `{`.
    fn new(text: &'a str, header_only: bool) -> Result<Self> {
        let mut lexer = Lexer { text, position: 0 };
        let mut tokens = Vec::new();
        while let Some(token) = lexer.next()? {
            let is_brace = token.0 == Token::LBrace;
            tokens.push(token);
            if header_only && is_brace {
                break;
            }
        }
        Ok(Self {
            text,
            tokens,
            position: 0,
            depth: 0,
            graph_attributes: AttributeMap::new(),
            nodes: IndexMap::new(),
            edges: Vec::new(),
        })
    }

    /// Parses a whole document into the header and the collected nodes, edges and attributes.
    fn parse(text: &'a str) -> Result<(DotHeader, Self)> {
        let mut parser = Self::new(text, false)?;
        let header = parser.header()?;
        parser.block(Scope::default(), true)?;
        if parser.position != parser.tokens.len() {
            return Err(parser.error("unexpected input after the graph"));
        }
        Ok((header, parser))
    }

    /// Reads the declaration, including its `{`.
    fn header(&mut self) -> Result<DotHeader> {
        let strict = self.keyword("strict");
        let directed = self.keyword("digraph");
        if !directed && !self.keyword("graph") {
            return Err(self.error("expected graph or digraph"));
        }
        let graph_id = match self.peek() {
            Some(Token::Word(_) | Token::Text(_) | Token::Html(_)) => Some(self.id()?),
            _ => None,
        };
        self.expect(Token::LBrace, "'{'")?;
        Ok(DotHeader {
            directed,
            strict,
            graph_id,
        })
    }

    /// An error at the current token, or at the end of the input.
    fn error(&self, message: &str) -> IoError {
        let offset = self
            .tokens
            .get(self.position)
            .map_or(self.text.len(), |(_, offset)| *offset);
        parse_error("DOT", self.text, offset, message)
    }

    fn token(&self, position: usize) -> Option<&Token> {
        self.tokens.get(position).map(|(token, _)| token)
    }

    fn peek(&self) -> Option<&Token> {
        self.token(self.position)
    }
    fn keyword(&mut self, word: &str) -> bool {
        if matches!(self.peek(), Some(Token::Word(v)) if v.eq_ignore_ascii_case(word)) {
            self.position += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, token: Token, name: &str) -> Result<()> {
        if self.peek() == Some(&token) {
            self.position += 1;
            Ok(())
        } else {
            Err(self.error(&format!("expected {name}")))
        }
    }
    fn id(&mut self) -> Result<String> {
        match self.peek() {
            Some(Token::Word(v) | Token::Text(v) | Token::Html(v)) => {
                let id = v.clone();
                self.position += 1;
                Ok(id)
            }
            _ => Err(self.error("expected identifier")),
        }
    }
    /// Reads the value of an attribute.
    fn value(&mut self) -> Result<Attribute> {
        let kind = match self.peek() {
            Some(Token::Html(_)) => AttributeType::Html,
            _ => AttributeType::String,
        };
        Ok(Attribute::new(self.id()?, kind))
    }
    fn attributes(&mut self) -> Result<AttributeMap> {
        let mut attrs = AttributeMap::new();
        while self.peek() == Some(&Token::LBracket) {
            self.position += 1;
            while self.peek() != Some(&Token::RBracket) {
                if self.peek().is_none() {
                    return Err(self.error("unterminated attribute list"));
                }
                if self.peek() == Some(&Token::Separator) {
                    self.position += 1;
                    continue;
                }
                let key = self.id()?;
                self.expect(Token::Equal, "'='")?;
                attrs.insert(key, self.value()?);
                if self.peek() == Some(&Token::Separator) {
                    self.position += 1;
                }
            }
            self.position += 1;
        }
        Ok(attrs)
    }
    fn add_node(&mut self, id: String, defaults: &AttributeMap) {
        self.nodes.entry(id).or_insert_with(|| defaults.clone());
    }
    fn endpoint(&mut self, scope: &Scope) -> Result<IndexSet<String>> {
        if self.keyword("subgraph")
            && matches!(
                self.peek(),
                Some(Token::Word(_) | Token::Text(_) | Token::Html(_))
            )
        {
            self.position += 1;
        }
        if self.peek() == Some(&Token::LBrace) {
            if self.depth == MAX_NESTING_DEPTH {
                return Err(too_deep("DOT", self.text, self.tokens[self.position].1));
            }
            self.position += 1;
            return self.block(scope.clone(), false);
        }
        let id = self.id()?;
        while self.peek() == Some(&Token::Colon) {
            self.position += 1;
            self.id()?;
        }
        self.add_node(id.clone(), &scope.node);
        Ok(IndexSet::from([id]))
    }
    /// Reads the statements of a block up to its `}` and returns the nodes it mentions.
    fn block(&mut self, mut scope: Scope, top: bool) -> Result<IndexSet<String>> {
        self.depth += 1;
        let mut members = IndexSet::new();
        while self.peek() != Some(&Token::RBrace) {
            if self.peek().is_none() {
                return Err(self.error("unterminated block, expected '}'"));
            }
            if self.peek() == Some(&Token::Separator) {
                self.position += 1;
                continue;
            }
            let kind = match self.peek() {
                Some(Token::Word(v)) if v.eq_ignore_ascii_case("graph") => Some(0),
                Some(Token::Word(v)) if v.eq_ignore_ascii_case("node") => Some(1),
                Some(Token::Word(v)) if v.eq_ignore_ascii_case("edge") => Some(2),
                _ => None,
            };
            if let Some(kind) = kind
                && self.token(self.position + 1) == Some(&Token::LBracket)
            {
                self.position += 1;
                let attrs = self.attributes()?;
                match kind {
                    0 => {
                        scope.graph.extend(attrs.clone());
                        if top {
                            self.graph_attributes.extend(attrs);
                        }
                    }
                    1 => scope.node.extend(attrs),
                    _ => scope.edge.extend(attrs),
                }
                continue;
            }
            if self.token(self.position + 1) == Some(&Token::Equal) {
                let key = self.id()?;
                self.position += 1;
                let value = self.value()?;
                if top {
                    self.graph_attributes.insert(key.clone(), value.clone());
                }
                scope.graph.insert(key, value);
                continue;
            }
            let left = self.endpoint(&scope)?;
            members.extend(left.iter().cloned());
            let mut groups = Vec::new();
            let mut previous = left;
            while self.peek() == Some(&Token::Arrow) {
                self.position += 1;
                let right = self.endpoint(&scope)?;
                members.extend(right.iter().cloned());
                groups.push((previous, right.clone()));
                previous = right;
            }
            let attrs = self.attributes()?;
            if groups.is_empty() {
                for id in previous {
                    if let Some(a) = self.nodes.get_mut(&id) {
                        a.extend(attrs.clone());
                    }
                }
            } else {
                let mut all = scope.edge.clone();
                all.extend(attrs);
                for (sources, targets) in groups {
                    for s in &sources {
                        for t in &targets {
                            self.edges.push((s.clone(), t.clone(), all.clone()));
                        }
                    }
                }
            }
            if self.peek() == Some(&Token::Separator) {
                self.position += 1;
            }
        }
        self.position += 1;
        self.depth -= 1;
        Ok(members)
    }
}

/// Imports a graph from Graphviz DOT.
///
/// The destination graph's directionality must match the DOT `graph` or
/// `digraph` declaration and it must support any loops or parallel edges in the
/// input. Vertex identifiers are reported to the vertex-attribute consumer
/// under the key `ID`; a named graph identifier is similarly reported to the
/// graph-attribute consumer. [`read_header`] tells the direction of a document
/// before you choose the graph type.
///
/// Quoted strings are read as [`quote_id`] describes: only `\"` and the
/// backslashes before a quote are decoded, and escapes such as `\n` stay in the
/// value. Blocks may be nested [`MAX_NESTING_DEPTH`] levels deep. Syntax errors
/// are [`IoError::Import`] with a message that starts with
/// `DOT line L, column C:`.
pub struct DotImporter<V, E = DefaultEdge> {
    vertex_factory: Option<VertexFactory<V>>,
    edge_factory: Option<EdgeFactory<E>>,
    graph_attr_consumer: Option<GraphAttributeConsumer>,
    vertex_attr_consumer: Option<ElementAttributeConsumer<V>>,
    edge_attr_consumer: Option<ElementAttributeConsumer<E>>,
}
impl<V, E> DotImporter<V, E> {
    /// Creates an importer which uses the destination graph's suppliers.
    pub fn new() -> Self {
        Self {
            vertex_factory: None,
            edge_factory: None,
            graph_attr_consumer: None,
            vertex_attr_consumer: None,
            edge_attr_consumer: None,
        }
    }
    /// Sets a factory which creates vertices from DOT identifiers.
    ///
    /// Configuring this factory replaces any attributes-aware vertex factory.
    pub fn set_vertex_factory(&mut self, mut f: impl FnMut(&str) -> V + 'static) {
        self.vertex_factory = Some(Box::new(move |id, _| Ok(f(id))));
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
        mut f: impl FnMut(&str) -> std::result::Result<V, crate::CallbackError> + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, _| f(id)));
    }
    /// Sets a factory which creates vertices from identifiers and attributes.
    ///
    /// The attribute map contains the defaults and explicit attributes known
    /// when the vertex is created. Configuring this factory replaces the
    /// identifier-only vertex factory.
    pub fn set_vertex_with_attributes_factory(
        &mut self,
        mut f: impl FnMut(&str, &AttributeMap) -> V + 'static,
    ) {
        self.vertex_factory = Some(Box::new(move |id, attributes| Ok(f(id, attributes))));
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
    /// Sets a factory which creates edges from their DOT attributes.
    pub fn set_edge_with_attributes_factory(
        &mut self,
        mut f: impl FnMut(&AttributeMap) -> E + 'static,
    ) {
        self.edge_factory = Some(Box::new(move |attributes| Ok(f(attributes))));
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
    /// Sets the consumer notified for every graph attribute.
    ///
    /// A named graph's identifier is also reported under the key `ID`.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn set_graph_attribute_consumer(
        &mut self,
        f: impl FnMut(&str, &Attribute) -> Result<()> + 'static,
    ) {
        self.graph_attr_consumer = Some(Box::new(f));
    }
    /// Sets the consumer notified for every vertex attribute.
    ///
    /// Each DOT vertex identifier is also reported under the key `ID`.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn set_vertex_attribute_consumer(
        &mut self,
        f: impl FnMut(&V, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.vertex_attr_consumer = Some(Box::new(f));
    }
    /// Sets the consumer notified for every edge attribute.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] if reading or writing fails, if the input is malformed, or if a user callback fails.
    pub fn set_edge_attribute_consumer(
        &mut self,
        f: impl FnMut(&E, &str, &Attribute) -> Result<()> + 'static,
    ) {
        self.edge_attr_consumer = Some(Box::new(f));
    }
}
impl<V, E> Default for DotImporter<V, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, E, G> GraphImporter<G> for DotImporter<V, E>
where
    G: GraphMut<Vertex = V, Edge = E>,
    V: Clone,
    E: Clone,
{
    fn import_graph<R: Read>(&mut self, graph: &mut G, mut input: R) -> Result<()> {
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        let (header, parsed) = Parser::parse(&text)?;
        if header.directed != graph.graph_type().directed {
            return Err(IoError::Import(
                "DOT graph direction does not match target graph".into(),
            ));
        }
        if let Some(consumer) = self.graph_attr_consumer.as_mut() {
            if let Some(id) = &header.graph_id {
                consumer("ID", &Attribute::from(id.clone()))?;
            }
            for (k, v) in &parsed.graph_attributes {
                consumer(k, v)?;
            }
        }
        let mut vertices = HashMap::new();
        for (id, attrs) in &parsed.nodes {
            let vertex = if let Some(f) = self.vertex_factory.as_mut() {
                f(id, attrs).map_err(IoError::Callback)?
            } else {
                graph.new_vertex()?
            };
            if !graph.add_vertex(vertex.clone()) {
                return Err(IoError::Import(
                    "DOT vertex factory produced duplicate".into(),
                ));
            }
            if let Some(c) = self.vertex_attr_consumer.as_mut() {
                c(&vertex, "ID", &Attribute::from(id.clone()))?;
                for (k, v) in attrs {
                    c(&vertex, k, v)?;
                }
            }
            vertices.insert(id.clone(), vertex);
        }
        let mut edges = parsed.edges;
        if header.strict {
            // Repeated edges are one edge, with the attributes of all of them.
            let mut merged = IndexMap::new();
            for (source, target, attrs) in edges {
                let key = if header.directed || source <= target {
                    (source.clone(), target.clone())
                } else {
                    (target.clone(), source.clone())
                };
                merged
                    .entry(key)
                    .or_insert_with(|| (source, target, AttributeMap::new()))
                    .2
                    .extend(attrs);
            }
            edges = merged.into_values().collect();
        }
        for (source, target, attrs) in edges {
            let (from, to) = (&vertices[&source], &vertices[&target]);
            let edge = callbacks::add_edge(graph, &mut self.edge_factory, from, to, &attrs, "DOT")?;
            if let Some(c) = self.edge_attr_consumer.as_mut() {
                for (k, v) in &attrs {
                    c(&edge, k, v)?;
                }
            }
        }
        Ok(())
    }
}

fn is_valid_unquoted_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let start = usize::from(bytes[0] == b'-');
    if start == bytes.len() {
        return false;
    }
    let number = &bytes[start..];
    let numeric = if number[0] == b'.' {
        number.len() > 1 && number[1..].iter().all(u8::is_ascii_digit)
    } else if number[0].is_ascii_digit() {
        let mut dot = false;
        number.iter().all(|b| {
            if *b == b'.' && !dot {
                dot = true;
                true
            } else {
                b.is_ascii_digit()
            }
        })
    } else {
        false
    };
    if numeric {
        return true;
    }
    let mut chars = value.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
}
/// Returns whether `value` is a syntactically valid DOT identifier.
///
/// Valid identifiers are alphabetic/underscore names, DOT numeric literals,
/// double-quoted strings, or HTML strings enclosed in angle brackets. A
/// double-quoted string must end at its last character: a quote inside it needs
/// an escape, see [`quote_id`]. The angle brackets of an HTML string must be
/// balanced.
pub fn is_valid_id(value: &str) -> bool {
    (value.starts_with('"') && read_quoted(value, 0).is_some_and(|(_, end)| end == value.len()))
        || is_html_id(value)
        || is_valid_unquoted_id(value)
}
/// Whether `value` is a reserved word, which is an identifier only in quotes.
fn is_keyword(value: &str) -> bool {
    ["strict", "graph", "digraph", "node", "edge", "subgraph"]
        .iter()
        .any(|keyword| value.eq_ignore_ascii_case(keyword))
}

/// Checks an identifier from a provider and quotes it when it is a keyword.
fn written_id(id: String, element: &str) -> Result<String> {
    if is_keyword(&id) {
        Ok(quote_id(&id))
    } else if is_valid_id(&id) {
        Ok(id)
    } else {
        Err(IoError::Export(format!("invalid DOT {element} id {id:?}")))
    }
}

/// Writes a name or value that may already be in DOT syntax, in quotes if it is not.
fn quoted_if_needed(value: &str) -> Cow<'_, str> {
    if is_valid_id(value) && !is_keyword(value) {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(quote_id(value))
    }
}

/// Writes an HTML value in angle brackets.
fn html_id(value: &str) -> Result<String> {
    let id = format!("<{value}>");
    if is_html_id(&id) {
        Ok(id)
    } else {
        Err(IoError::Export(format!(
            "the angle brackets of the DOT HTML value {value:?} are not balanced"
        )))
    }
}

/// Renders the value of a graph attribute, which may already be written in DOT syntax.
fn graph_attribute_value(value: &Attribute) -> Result<Cow<'_, str>> {
    let text = value.value();
    let has_brackets = is_html_id(text) && !text.ends_with("/>");
    if value.attribute_type() == AttributeType::Html && !has_brackets {
        html_id(text).map(Cow::Owned)
    } else {
        Ok(quoted_if_needed(text))
    }
}

fn render_attributes(attrs: AttributeMap) -> Result<String> {
    if attrs.is_empty() {
        return Ok(String::new());
    }
    let mut out = String::from(" [ ");
    for (name, value) in attrs {
        out.push_str(&quoted_if_needed(&name));
        out.push('=');
        match value.attribute_type() {
            AttributeType::Html => out.push_str(&html_id(value.value())?),
            AttributeType::Identifier => out.push_str(&quoted_if_needed(value.value())),
            _ => out.push_str(&quote_id(value.value())),
        }
        out.push(' ');
    }
    out.push(']');
    Ok(out)
}

#[derive(Debug, Clone)]
/// A subgraph definition included by [`DotExporter`].
///
/// Vertices and edges must belong to the graph being exported. Both attribute
/// maps preserve insertion order.
pub struct DotSubgraph<V, E> {
    /// Vertices whose identifiers are repeated inside the subgraph block.
    pub vertices: Vec<V>,
    /// The edges of the subgraph.
    ///
    /// If the graph allows parallel edges, an edge is written only in the first subgraph that has
    /// it, because each statement would be another edge.
    pub edges: Vec<E>,
    /// Graph attributes written as assignments inside the subgraph block.
    pub graph_attributes: AttributeMap,
    /// Attributes of the cluster, written as a `graph [ ... ]` statement inside the subgraph block.
    pub cluster_attributes: AttributeMap,
}
impl<V, E> DotSubgraph<V, E> {
    /// Creates a subgraph with the supplied members and no attributes.
    pub fn new(vertices: impl IntoIterator<Item = V>, edges: impl IntoIterator<Item = E>) -> Self {
        Self {
            vertices: vertices.into_iter().collect(),
            edges: edges.into_iter().collect(),
            graph_attributes: AttributeMap::new(),
            cluster_attributes: AttributeMap::new(),
        }
    }
}
type SubgraphProvider<V, E> = Box<dyn Fn() -> IndexMap<String, DotSubgraph<V, E>>>;
/// Exports a graph in Graphviz DOT format.
///
/// Vertices receive sequential integer identifiers by default. A graph ID,
/// graph/vertex/edge attributes, and named subgraphs can be supplied through
/// providers. Generated graph, vertex, and subgraph identifiers are validated
/// against DOT's identifier grammar; [`quote_id`] turns any text into a valid
/// identifier. Identifiers that are keywords, such as `node`, are written in
/// quotes. Attribute values are quoted the same way, except HTML values
/// ([`AttributeType::Html`]), which are written in angle brackets. Attribute names
/// and values of type [`AttributeType::Identifier`] that are DOT identifiers, also
/// in quotes, are written as they are; others are quoted.
pub struct DotExporter<V, E> {
    base: BaseExporter<V, E>,
    subgraph_provider: Option<SubgraphProvider<V, E>>,
}
impl<V, E> DotExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    /// Creates an exporter with sequential integer vertex identifiers.
    pub fn new() -> Self {
        let mut ids = IntegerIdProvider::new();
        Self {
            base: BaseExporter::new(move |v| ids.id(v)),
            subgraph_provider: None,
        }
    }
    /// Creates an exporter using `p` to generate vertex identifiers.
    pub fn with_vertex_id_provider(p: impl FnMut(&V) -> String + 'static) -> Self {
        Self {
            base: BaseExporter::new(p),
            subgraph_provider: None,
        }
    }
    /// Sets the provider used to generate the graph identifier.
    ///
    /// The default graph identifier is `G`.
    pub fn set_graph_id_provider(&mut self, p: impl FnMut() -> String + 'static) {
        self.base.set_graph_id_provider(p);
    }
    /// Sets the function that supplies the attributes of the graph.
    ///
    /// A value that is a DOT identifier, including one in quotes, is written as it is; any other
    /// value, and a keyword such as `node`, is quoted.
    pub fn set_graph_attribute_provider(&mut self, p: impl Fn() -> AttributeMap + 'static) {
        self.base.set_graph_attribute_provider(p);
    }
    /// Sets the function that supplies the attributes written for each vertex.
    pub fn set_vertex_attribute_provider(&mut self, p: impl Fn(&V) -> AttributeMap + 'static) {
        self.base.set_vertex_attribute_provider(p);
    }
    /// Sets the function that supplies the attributes written for each edge.
    pub fn set_edge_attribute_provider(&mut self, p: impl Fn(&E) -> AttributeMap + 'static) {
        self.base.set_edge_attribute_provider(p);
    }
    /// Sets the provider of named subgraphs.
    ///
    /// The returned map's keys are DOT subgraph identifiers and its iteration
    /// order determines output order.
    pub fn set_subgraph_provider(
        &mut self,
        p: impl Fn() -> IndexMap<String, DotSubgraph<V, E>> + 'static,
    ) {
        self.subgraph_provider = Some(Box::new(p));
    }
}
impl<V, E> Default for DotExporter<V, E>
where
    V: Clone + Eq + Hash + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<V, E, G> GraphExporter<G> for DotExporter<V, E>
where
    G: Graph<Vertex = V, Edge = E>,
    V: Clone + Eq + Hash + 'static,
    E: Clone + Eq + Hash,
{
    fn export_graph<W: Write>(&mut self, graph: &G, mut output: W) -> Result<()> {
        let graph_id = self.base.graph_id().unwrap_or_else(|| "G".into());
        let graph_id = written_id(graph_id, "graph")?;
        writeln!(
            output,
            "{}{} {} {{",
            if graph.graph_type().multiple_edges {
                ""
            } else {
                "strict "
            },
            if graph.graph_type().directed {
                "digraph"
            } else {
                "graph"
            },
            graph_id
        )?;
        if let Some(attrs) = self.base.graph_attributes() {
            for (k, v) in attrs {
                writeln!(
                    output,
                    "  {}={};",
                    quoted_if_needed(&k),
                    graph_attribute_value(&v)?
                )?;
            }
        }
        let mut ids = HashMap::new();
        let mut used = HashSet::new();
        for vertex in graph.vertices() {
            let vertex = vertex.borrow();
            let id = written_id(self.base.vertex_id(vertex)?, "vertex")?;
            // x and "x" are the same identifier
            let name = read_quoted(&id, 0).filter(|_| id.starts_with('"'));
            if !used.insert(name.map_or_else(|| id.clone(), |(name, _)| name)) {
                return Err(crate::exporter::duplicate_id(&id));
            }
            ids.insert(vertex.clone(), id.clone());
            writeln!(
                output,
                "  {}{};",
                id,
                self.base
                    .vertex_attributes(vertex)
                    .map(render_attributes)
                    .transpose()?
                    .unwrap_or_default()
            )?;
        }
        let connector = if graph.graph_type().directed {
            " -> "
        } else {
            " -- "
        };
        let subgraphs = self
            .subgraph_provider
            .as_ref()
            .map(|provider| provider())
            .unwrap_or_default();
        // Unless the graph is strict, every statement is another edge. So an edge of a subgraph is
        // written only there, and only in the first one that has it.
        let mut in_subgraphs: HashSet<E> = HashSet::new();
        if graph.graph_type().multiple_edges {
            in_subgraphs.extend(subgraphs.values().flat_map(|s| s.edges.iter().cloned()));
        }
        for edge in graph.edges() {
            let edge = edge.borrow();
            if !in_subgraphs.contains(edge) {
                write_edge(&mut output, graph, edge, &ids, connector, "  ", &self.base)?;
            }
        }
        {
            for (name, subgraph) in subgraphs {
                let name = written_id(name, "subgraph")?;
                writeln!(output, "  subgraph {name} {{")?;
                if !subgraph.cluster_attributes.is_empty() {
                    writeln!(
                        output,
                        "    graph{};",
                        render_attributes(subgraph.cluster_attributes)?
                    )?;
                }
                for (k, v) in subgraph.graph_attributes {
                    writeln!(
                        output,
                        "    {}={};",
                        quoted_if_needed(&k),
                        graph_attribute_value(&v)?
                    )?;
                }
                for vertex in &subgraph.vertices {
                    writeln!(
                        output,
                        "    {};",
                        ids.get(vertex).ok_or_else(|| IoError::Export(
                            "DOT subgraph contains an unknown vertex".into()
                        ))?
                    )?;
                }
                for edge in &subgraph.edges {
                    if graph.graph_type().multiple_edges && !in_subgraphs.remove(edge) {
                        continue;
                    }
                    write_edge(
                        &mut output,
                        graph,
                        edge,
                        &ids,
                        connector,
                        "    ",
                        &self.base,
                    )?;
                }
                writeln!(output, "  }}")?;
            }
        }
        writeln!(output, "}}")?;
        Ok(())
    }
}
fn write_edge<V, E, G, W>(
    output: &mut W,
    graph: &G,
    edge: &E,
    ids: &HashMap<V, String>,
    connector: &str,
    indent: &str,
    base: &BaseExporter<V, E>,
) -> Result<()>
where
    G: Graph<Vertex = V, Edge = E>,
    V: Clone + Eq + Hash,
    E: Clone + Eq + Hash,
    W: Write,
{
    let (source, target) = crate::exporter::edge_endpoints(graph, edge)?;
    writeln!(
        output,
        "{indent}{}{}{}{};",
        ids.get(source)
            .ok_or_else(crate::exporter::missing_endpoint)?,
        connector,
        ids.get(target)
            .ok_or_else(crate::exporter::missing_endpoint)?,
        base.edge_attributes(edge)
            .map(render_attributes)
            .transpose()?
            .unwrap_or_default()
    )?;
    Ok(())
}
