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

//! Callback types shared by the importers of formats with attributes.

use crate::{Attribute, AttributeMap, CallbackError, IoError, Result};
use jgrapht::GraphMut;

/// Creates a vertex from its identifier in the input and its attributes.
pub(crate) type VertexFactory<V, Id = str> =
    Box<dyn FnMut(&Id, &AttributeMap) -> Result<V, CallbackError>>;
/// Creates an edge from its attributes.
pub(crate) type EdgeFactory<E> = Box<dyn FnMut(&AttributeMap) -> Result<E, CallbackError>>;
pub(crate) type GraphAttributeConsumer = Box<dyn FnMut(&str, &Attribute) -> Result<()>>;
/// Receives an attribute of a vertex or an edge.
pub(crate) type ElementAttributeConsumer<T> = Box<dyn FnMut(&T, &str, &Attribute) -> Result<()>>;

/// Adds an edge made by `factory`, or by the graph when there is none.
pub(crate) fn add_edge<G: GraphMut>(
    graph: &mut G,
    factory: &mut Option<EdgeFactory<G::Edge>>,
    from: &G::Vertex,
    to: &G::Vertex,
    attributes: &AttributeMap,
    format: &str,
) -> Result<G::Edge>
where
    G::Edge: Clone,
{
    let edge = if let Some(factory) = factory {
        let edge = factory(attributes).map_err(IoError::Callback)?;
        graph.add_edge_with(from, to, edge.clone())?.then_some(edge)
    } else {
        graph.add_edge(from, to)?
    };
    edge.ok_or_else(|| IoError::Import(format!("graph rejected {format} edge")))
}
