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

//! Shared identifier and attribute-provider support for graph exporters.

#![deny(missing_docs)]

use crate::{AttributeMap, IoError, Result};
use indexmap::IndexMap;
use jgrapht::GraphExt;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// Assigns stable, sequential string identifiers in first-seen order.
#[derive(Debug, Clone)]
pub struct IntegerIdProvider<T> {
    next_id: i64,
    ids: HashMap<T, i64>,
}

impl<T> Default for IntegerIdProvider<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> IntegerIdProvider<T> {
    /// Creates a provider whose first identifier is `"1"`.
    pub fn new() -> Self {
        Self::with_start(1)
    }

    /// Creates a provider whose first identifier is the decimal form of `next_id`.
    pub fn with_start(next_id: i64) -> Self {
        Self {
            next_id,
            ids: HashMap::new(),
        }
    }
}

impl<T: Clone + Eq + Hash> IntegerIdProvider<T> {
    /// Returns the stable identifier assigned to `value`, allocating one on first use.
    pub fn id(&mut self, value: &T) -> String {
        let id = self.ids.entry(value.clone()).or_insert_with(|| {
            let id = self.next_id;
            self.next_id += 1;
            id
        });
        id.to_string()
    }
}

type GraphIdProvider = Box<dyn FnMut() -> String>;
type GraphAttributeProvider = Box<dyn Fn() -> AttributeMap>;
type IdProvider<T> = Box<dyn FnMut(&T) -> String>;
type AttributeProvider<T> = Box<dyn Fn(&T) -> AttributeMap>;

/// Shared provider configuration used by text and XML exporters.
pub struct BaseExporter<V, E> {
    graph_id_provider: Option<GraphIdProvider>,
    graph_attribute_provider: Option<GraphAttributeProvider>,
    vertex_id_provider: IdProvider<V>,
    vertex_attribute_provider: Option<AttributeProvider<V>>,
    edge_id_provider: Option<IdProvider<E>>,
    edge_attribute_provider: Option<AttributeProvider<E>>,
}

impl<V, E> BaseExporter<V, E> {
    /// Creates shared exporter state with the required vertex identifier provider.
    pub fn new(provider: impl FnMut(&V) -> String + 'static) -> Self {
        Self {
            graph_id_provider: None,
            graph_attribute_provider: None,
            vertex_id_provider: Box::new(provider),
            vertex_attribute_provider: None,
            edge_id_provider: None,
            edge_attribute_provider: None,
        }
    }

    /// Sets the function that supplies the identifier of the graph itself, for formats that name the graph.
    pub fn set_graph_id_provider(&mut self, provider: impl FnMut() -> String + 'static) {
        self.graph_id_provider = Some(Box::new(provider));
    }

    /// Returns whether a graph identifier provider is configured.
    pub fn has_graph_id_provider(&self) -> bool {
        self.graph_id_provider.is_some()
    }

    /// Removes the graph identifier provider.
    pub fn clear_graph_id_provider(&mut self) {
        self.graph_id_provider = None;
    }

    /// Sets the provider for graph-level attributes.
    pub fn set_graph_attribute_provider(&mut self, provider: impl Fn() -> AttributeMap + 'static) {
        self.graph_attribute_provider = Some(Box::new(provider));
    }

    /// Returns whether a graph attribute provider is configured.
    pub fn has_graph_attribute_provider(&self) -> bool {
        self.graph_attribute_provider.is_some()
    }

    /// Removes the graph attribute provider.
    pub fn clear_graph_attribute_provider(&mut self) {
        self.graph_attribute_provider = None;
    }

    /// Replaces the required vertex identifier provider.
    pub fn set_vertex_id_provider(&mut self, provider: impl FnMut(&V) -> String + 'static) {
        self.vertex_id_provider = Box::new(provider);
    }

    /// Sets the provider for per-vertex attributes.
    pub fn set_vertex_attribute_provider(
        &mut self,
        provider: impl Fn(&V) -> AttributeMap + 'static,
    ) {
        self.vertex_attribute_provider = Some(Box::new(provider));
    }

    /// Returns whether a vertex attribute provider is configured.
    pub fn has_vertex_attribute_provider(&self) -> bool {
        self.vertex_attribute_provider.is_some()
    }

    /// Removes the vertex attribute provider.
    pub fn clear_vertex_attribute_provider(&mut self) {
        self.vertex_attribute_provider = None;
    }

    /// Sets the function that supplies an identifier for each edge; without it edges are written without one.
    pub fn set_edge_id_provider(&mut self, provider: impl FnMut(&E) -> String + 'static) {
        self.edge_id_provider = Some(Box::new(provider));
    }

    /// Returns whether an edge identifier provider is configured.
    pub fn has_edge_id_provider(&self) -> bool {
        self.edge_id_provider.is_some()
    }

    /// Removes the edge identifier provider.
    pub fn clear_edge_id_provider(&mut self) {
        self.edge_id_provider = None;
    }

    /// Sets the provider for per-edge attributes.
    pub fn set_edge_attribute_provider(&mut self, provider: impl Fn(&E) -> AttributeMap + 'static) {
        self.edge_attribute_provider = Some(Box::new(provider));
    }

    /// Returns whether an edge attribute provider is configured.
    pub fn has_edge_attribute_provider(&self) -> bool {
        self.edge_attribute_provider.is_some()
    }

    /// Removes the edge attribute provider.
    pub fn clear_edge_attribute_provider(&mut self) {
        self.edge_attribute_provider = None;
    }

    /// Invokes the graph identifier provider, or returns `None` when none is configured.
    pub fn graph_id(&mut self) -> Option<String> {
        self.graph_id_provider.as_mut().map(|provider| provider())
    }

    /// Invokes the graph attribute provider, or returns `None` when none is configured.
    pub fn graph_attributes(&self) -> Option<AttributeMap> {
        self.graph_attribute_provider
            .as_ref()
            .map(|provider| provider())
    }

    /// Returns one graph attribute by key from a freshly provided attribute map.
    pub fn graph_attribute(&self, key: &str) -> Option<crate::Attribute> {
        self.graph_attributes()?.shift_remove(key)
    }

    /// Returns the identifier for `vertex`.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::Export`] if the provider returns an empty identifier.
    pub fn vertex_id(&mut self, vertex: &V) -> Result<String> {
        let id = (self.vertex_id_provider)(vertex);
        if id.is_empty() {
            Err(IoError::Export("vertex identifier cannot be empty".into()))
        } else {
            Ok(id)
        }
    }

    /// Invokes the vertex attribute provider for `vertex`, if configured.
    pub fn vertex_attributes(&self, vertex: &V) -> Option<AttributeMap> {
        self.vertex_attribute_provider
            .as_ref()
            .map(|provider| provider(vertex))
    }

    /// Returns one attribute for `vertex` by key from a freshly provided attribute map.
    pub fn vertex_attribute(&self, vertex: &V, key: &str) -> Option<crate::Attribute> {
        self.vertex_attributes(vertex)?.shift_remove(key)
    }

    /// Invokes the edge identifier provider for `edge`, if configured.
    pub fn edge_id(&mut self, edge: &E) -> Option<String> {
        self.edge_id_provider
            .as_mut()
            .map(|provider| provider(edge))
    }

    /// Invokes the edge attribute provider for `edge`, if configured.
    pub fn edge_attributes(&self, edge: &E) -> Option<AttributeMap> {
        self.edge_attribute_provider
            .as_ref()
            .map(|provider| provider(edge))
    }

    /// Returns one attribute for `edge` by key from a freshly provided attribute map.
    pub fn edge_attribute(&self, edge: &E, key: &str) -> Option<crate::Attribute> {
        self.edge_attributes(edge)?.shift_remove(key)
    }
}

/// Both endpoints of `edge`.
///
/// A [`Graph`](jgrapht::Graph) must give every edge it yields a source and a target that are
/// vertices of the graph (its integrity contract). A graph that does not makes the export fail with
/// [`IoError::Export`] rather than panic or write a reference to a vertex that is not exported.
pub(crate) fn edge_endpoints<'g, G: jgrapht::Graph>(
    graph: &'g G,
    edge: &G::Edge,
) -> Result<(&'g G::Vertex, &'g G::Vertex)> {
    match (graph.edge_source(edge), graph.edge_target(edge)) {
        (Some(source), Some(target)) => {
            if graph.contains_vertex(source) && graph.contains_vertex(target) {
                Ok((source, target))
            } else {
                Err(missing_endpoint())
            }
        }
        _ => Err(IoError::Export(
            "an edge of the graph has no source or target vertex".into(),
        )),
    }
}

/// The weight of `edge`, which a graph must provide for every edge it yields; a graph that does not
/// makes the export fail with [`IoError::Export`] rather than panic.
pub(crate) fn edge_weight<G: jgrapht::Graph>(graph: &G, edge: &G::Edge) -> Result<f64> {
    graph
        .edge_weight(edge)
        .ok_or_else(|| IoError::Export("an edge of the graph has no weight".into()))
}

/// The error for an edge endpoint that has no vertex id, because it is not a vertex of the graph.
pub(crate) fn missing_endpoint() -> IoError {
    IoError::Export("an edge endpoint is not a vertex of the graph".into())
}

/// The identifiers of the vertices of `graph`, in its order.
///
/// Two vertices with the same identifier are an [`IoError::Export`]: a reader would merge them.
pub(crate) fn vertex_ids<G>(
    base: &mut BaseExporter<G::Vertex, G::Edge>,
    graph: &G,
) -> Result<IndexMap<G::Vertex, String>>
where
    G: jgrapht::Graph,
    G::Vertex: Clone + Eq + Hash,
{
    let mut ids = IndexMap::new();
    let mut used = HashSet::new();
    for vertex in graph.vertices_cloned() {
        let id = base.vertex_id(&vertex)?;
        if !used.insert(id.clone()) {
            return Err(duplicate_id(&id));
        }
        ids.insert(vertex, id);
    }
    Ok(ids)
}

pub(crate) fn duplicate_id(id: &str) -> IoError {
    IoError::Export(format!("more than one vertex has the identifier {id:?}"))
}

/// The identifiers of the endpoints of `edge`; see [`edge_endpoints`].
pub(crate) fn endpoint_ids<'i, G>(
    graph: &G,
    edge: &G::Edge,
    ids: &'i IndexMap<G::Vertex, String>,
) -> Result<(&'i str, &'i str)>
where
    G: jgrapht::Graph,
    G::Vertex: Eq + Hash,
{
    let (source, target) = edge_endpoints(graph, edge)?;
    match (ids.get(source), ids.get(target)) {
        (Some(source), Some(target)) => Ok((source, target)),
        _ => Err(missing_endpoint()),
    }
}

/// Java's `Double.toString`, which differs from Rust for integral finite values.
pub(crate) fn format_f64(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value == f64::INFINITY {
        return "Infinity".into();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".into();
    }
    let mut text = value.to_string();
    if value.is_finite() && value.fract() == 0.0 && !text.contains(['e', 'E']) {
        text.push_str(".0");
    }
    text
}
