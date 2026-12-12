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

//! Egonet of a vertex (`EgonetGraphGenerator`).

use super::require_directed_or_undirected;
use crate::alg::shortestpath::BfsShortestPath;
use crate::graph::{Graph, GraphExt, GraphMutExt, OutgoingGraph};
use crate::{GraphError, GraphMut, Result};

/// Generator that produces the egonet of a given vertex in a graph.
///
/// The general egonet description that led to this implementation is described in the paper:
/// Linton C. Freeman (1981), Centered Graphs and The Structure of Ego Networks.
///
/// The generator searches for paths from the given ego vertex to all vertices within the
/// specified radius and generates a new graph containing the vertices found, along with the edges
/// connecting them. Distances count edges; weights are ignored. In a directed graph the search
/// follows edge directions, so the egonet holds the vertices the ego reaches within the radius.
///
/// The radius, whether the ego itself is included, and whether the edges of the egonet are new
/// edges or the edges of the source graph can be configured. Self-loops are never copied.
///
/// # Rust notes
///
/// JGraphT's generator implements `GraphGenerator`, whose targets create their own vertices; the
/// egonet copies the vertices of the source graph instead, so like
/// [`Complement`](super::Complement) it is a value with a [`generate_into`](Self::generate_into)
/// method. The vertex set is found with [`BfsShortestPath::single_source_within`] for directed
/// and undirected graphs alike (JGraphT runs Dijkstra on an unweighted view for directed graphs,
/// which reaches the same vertices).
///
/// ```
/// use jgrapht::generate::EgonetGraphGenerator;
/// use jgrapht::*;
///
/// let mut g = UGraph::<u32>::simple();
/// for (u, v) in [(0, 1), (0, 2), (1, 2), (2, 3), (3, 4)] {
///     g.add_edge_with_vertices(u, v)?;
/// }
/// let mut egonet = UGraph::<u32>::simple();
/// EgonetGraphGenerator::new(&g, 0)?.generate_into(&mut egonet)?;
/// assert_eq!(egonet.vertex_count(), 3);
/// assert_eq!(egonet.edge_count(), 3); // the triangle 0, 1, 2
///
/// let mut ball = UGraph::<u32>::simple();
/// EgonetGraphGenerator::new(&g, 0)?
///     .radius(2)
///     .include_ego(false)
///     .generate_into(&mut ball)?;
/// assert!(ball.contains_vertex(&3) && !ball.contains_vertex(&0));
/// # Ok::<(), GraphError>(())
/// ```
pub struct EgonetGraphGenerator<'g, G: Graph> {
    graph: &'g G,
    ego: G::Vertex,
    radius: usize,
    include_ego: bool,
}

impl<'g, G: OutgoingGraph> EgonetGraphGenerator<'g, G> {
    /// Default radius: the ego and its neighbours.
    pub const DEFAULT_RADIUS: usize = 1;

    /// Creates a generator for the egonet of `ego` with radius [`Self::DEFAULT_RADIUS`],
    /// including the ego.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::VertexNotFound`] if `ego` is not a vertex of `graph`, and
    /// [`GraphError::InvalidGraph`] if `graph` has both directed and undirected edges.
    pub fn new(graph: &'g G, ego: G::Vertex) -> Result<Self> {
        if !graph.contains_vertex(&ego) {
            return Err(GraphError::VertexNotFound);
        }
        require_directed_or_undirected(&graph.graph_type())?;
        Ok(EgonetGraphGenerator {
            graph,
            ego,
            radius: Self::DEFAULT_RADIUS,
            include_ego: true,
        })
    }

    /// Includes the vertices at most `radius` edges away from the ego. A radius of zero gives the
    /// ego alone.
    pub fn radius(mut self, radius: usize) -> Self {
        self.radius = radius;
        self
    }

    /// Whether the egonet contains the ego vertex (and its edges); the default is `true`.
    pub fn include_ego(mut self, include_ego: bool) -> Self {
        self.include_ego = include_ego;
        self
    }

    /// The vertices of the egonet by distance from the ego, ties in the graph's vertex order.
    pub(crate) fn vertices(&self) -> Vec<G::Vertex> {
        let paths = BfsShortestPath::new(self.graph)
            .single_source_within(&self.ego, self.radius as f64)
            .expect("the constructor checked that the ego is a vertex");
        let mut order: Vec<(f64, usize, G::Vertex)> = Vec::new();
        for v in self.graph.vertices_cloned() {
            if let Some(d) = paths.weight(&v) {
                order.push((d, order.len(), v));
            }
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        order
            .into_iter()
            .map(|(_, _, v)| v)
            .filter(|v| self.include_ego || *v != self.ego)
            .collect()
    }

    /// Edges of the source between vertices of the egonet, once each and without self-loops,
    /// with their endpoints in the source's orientation.
    pub(crate) fn edges(&self, vertices: &[G::Vertex]) -> Vec<(G::Vertex, G::Vertex, G::Edge)> {
        let members: std::collections::HashSet<&G::Vertex> = vertices.iter().collect();
        let mut edges = Vec::new();
        for v in vertices {
            for e in self.graph.out_edges_of(v) {
                let Some(target) = self.graph.edge_target(e) else {
                    continue;
                };
                // an undirected edge is listed by both endpoints; take it from its source
                if target != v && members.contains(target) {
                    edges.push((v.clone(), target.clone(), e.clone()));
                }
            }
        }
        edges
    }

    /// Adds the egonet to `target` with new edges created by the target's edge factory
    /// (JGraphT's default). Edges the target refuses, such as parallel edges of a simple
    /// target, are skipped.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated, for example when the target
    /// cannot create edges.
    pub fn generate_into<T: GraphMut<Vertex = G::Vertex>>(&self, target: &mut T) -> Result<()> {
        let vertices = self.vertices();
        target.add_vertices(vertices.iter().cloned());
        for (u, v, _) in self.edges(&vertices) {
            target.add_edge(&u, &v)?;
        }
        Ok(())
    }

    /// Adds the egonet to `target` reusing the edges of the source graph (JGraphT's
    /// `newEdges = false`). A weighted target receives the weights of the source edges.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated, for example when an edge of
    /// the source is already in the target between other vertices.
    pub fn generate_into_with_source_edges<T>(&self, target: &mut T) -> Result<()>
    where
        T: GraphMut<Vertex = G::Vertex, Edge = G::Edge>,
    {
        let vertices = self.vertices();
        target.add_vertices(vertices.iter().cloned());
        let weighted = target.graph_type().weighted;
        for (u, v, e) in self.edges(&vertices) {
            if target.add_edge_with(&u, &v, e.clone())? && weighted {
                target.set_edge_weight(&e, self.graph.weight_of(&e))?;
            }
        }
        Ok(())
    }
}
