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

use super::number::BlossomNumber;
use super::options::DualUpdateStrategy;
use super::primal::BlossomVPrimalUpdater;
use super::state::BlossomVState;
use super::types::{EdgeId, TreeEdgeId, TreeId};
use crate::error::{GraphError, Result};
use crate::graph::Graph;
use std::time::Instant;

const PROCESSED_TREE: usize = usize::MAX;

/// This class is used by `KolmogorovWeightedPerfectMatching` to perform dual updates, thus
/// increasing the dual objective function value and creating new tight edges.
///
/// This class currently supports three types of dual updates: single tree, multiple trees fixed
/// delta, and multiple tree variable delta. The first one is used to updates duals of a single tree,
/// when at least one of the `BlossomVOptions#updateDualsBefore` or
/// `BlossomVOptions#updateDualsAfter` is true. The latter two are used to update the duals
/// globally and are defined by the `BlossomVOptions`.
///
/// There are two type of constraints on a dual change of a tree: in-tree and cross-tree. In-tree
/// constraints are imposed by the infinity edges, (+, +) in-tree edges and "-" blossoms. Cross-tree
/// constraints are imposed by (+, +), (+, -) and (-, +) cross-tree edges. With respect to this
/// classification of constraints the following strategies of changing the duals can be used:
///
/// - Single tree strategy greedily increases the duals of the tree with respect to the in-tree and
///   cross-tree constraints. This can result in a zero-change update. If a tight (+, +) cross-tree
///   edge is encountered during this operation, an immediate augmentation is performed
///   afterwards.
///
/// - Multiple tree fixed delta approach considers only in-tree constraints and constraints imposed
///   by the (+, +) cross-tree edges. Since this approach increases the trees' epsilons by the same
///   amount, it doesn't need to consider other two dual constraints. If a tight (+, +) cross-tree edge
///   is encountered during this operation, an immediate augmentation is performed afterwards.
///
/// - Multiple tree variable delta approach considers all types of constraints. It determines a
///   connected components in the auxiliary graph, where only tight (-, +) and (+, -) cross-tree edges
///   are present. For these connected components it computes the same dual change, therefore the
///   constraints imposed by the (-, +) and (+, -) cross-tree edges can't be violated. If a tight (+,
///   +) cross-tree edge is encountered during this operation, an immediate augmentation is performed
///   afterwards.
pub(crate) struct BlossomVDualUpdater;

impl BlossomVDualUpdater {
    /// Performs global dual update. Operates on the whole graph and updates duals according to the
    /// strategy defined by `BlossomVOptions#dualUpdateStrategy`. Returns whether a dual changed.
    pub(crate) fn update_duals<G: Graph, N: BlossomNumber>(
        state: &mut BlossomVState<G, N>,
        strategy: DualUpdateStrategy,
    ) -> Result<bool> {
        let start = Instant::now();
        let roots = Self::roots(state);
        for root in &roots {
            let tree = state.arena.nodes[*root].tree.expect("root tree");
            let eps = Self::get_eps(state, tree);
            state.arena.trees[tree].accumulated_eps = eps - state.arena.trees[tree].eps.clone();
        }
        let augment_edge = match strategy {
            DualUpdateStrategy::MultipleTreeFixedDelta => Self::multiple_tree_fixed_delta(state)?,
            DualUpdateStrategy::MultipleTreeConnectedComponents => {
                Self::update_connected_components(state)?
            }
        };

        let mut changed = false;
        for root in roots {
            let tree = state.arena.nodes[root].tree.expect("root tree");
            let delta = state.arena.trees[tree].accumulated_eps.clone();
            if delta > N::epsilon() {
                changed = true;
                state.arena.trees[tree].eps += delta;
            }
        }
        state.statistics.dual_updates_time_ns += start.elapsed().as_nanos();
        if let Some(edge) = augment_edge {
            BlossomVPrimalUpdater::augment(state, edge);
        }
        Ok(changed)
    }

    /// Updates the duals of the single tree. This method takes into account both in-tree and
    /// cross-tree constraints. If possible, it also finds a cross-tree (+, +) edge of minimum slack
    /// and performs an augmentation.
    pub(crate) fn update_duals_single<G: Graph, N: BlossomNumber>(
        state: &mut BlossomVState<G, N>,
        tree: TreeId,
    ) -> Result<bool> {
        let start = Instant::now();
        let mut eps = Self::get_eps(state, tree);
        let mut eps_augment = state.limits.infinity.clone();
        let mut augment_edge = None;
        for (tree_edge, direction) in state.arena.tree_edges(tree) {
            let opposite =
                state.arena.tree_edges[tree_edge].head[direction].expect("opposite tree");
            if let Some(edge) = Self::heap_min_plus_plus(state, tree_edge) {
                let candidate =
                    state.arena.edges[edge].slack.clone() - state.arena.trees[opposite].eps.clone();
                if candidate < eps_augment {
                    eps_augment = candidate;
                    augment_edge = Some(edge);
                }
            }
            let current_direction = state.arena.trees[opposite].current_direction;
            if let Some(edge) = Self::heap_min_plus_minus(state, tree_edge, current_direction) {
                let candidate =
                    state.arena.edges[edge].slack.clone() + state.arena.trees[opposite].eps.clone();
                if candidate < eps {
                    eps = candidate;
                }
            }
        }
        eps = eps.min_of(eps_augment.clone());
        if eps > state.limits.no_matching_threshold {
            return Err(GraphError::Infeasible);
        }
        let mut delta = N::zero();
        if eps > state.arena.trees[tree].eps {
            delta = eps.clone() - state.arena.trees[tree].eps.clone();
            state.arena.trees[tree].eps = eps;
        }
        state.statistics.dual_updates_time_ns += start.elapsed().as_nanos();
        if let Some(augment_edge) = augment_edge
            && eps_augment <= state.arena.trees[tree].eps
        {
            BlossomVPrimalUpdater::augment(state, augment_edge);
            Ok(false)
        } else {
            Ok(delta > N::epsilon())
        }
    }

    /// Computes and returns the value which can be assigned to the `tree.eps` so that it
    /// doesn't violate in-tree constraints. In other words, `getEps(tree) - tree.eps` is the
    /// resulting dual change wrt. in-tree constraints. The computed value is always greater than or
    /// equal to the `tree.eps`, can violate the cross-tree constraints, and can be equal to
    /// `KolmogorovWeightedPerfectMatching#INFINITY`.
    fn get_eps<G: Graph, N: BlossomNumber>(state: &BlossomVState<G, N>, tree: TreeId) -> N {
        let value = &state.arena.trees[tree];
        let mut eps = state.limits.infinity.clone();
        if let Some((_, _, &edge)) = value.plus_infinity_edges.peek_entry() {
            eps = eps.min_of(state.arena.edges[edge].slack.clone());
        }
        if let Some((_, _, &node)) = value.minus_blossoms.peek_entry() {
            eps = eps.min_of(state.arena.nodes[node].dual.clone());
        }
        if let Some((_, _, &edge)) = value.plus_plus_edges.peek_entry() {
            eps = eps.min_of(state.arena.edges[edge].slack.clone().half());
        }
        eps
    }

    /// Updates duals by iterating through trees and greedily increasing their dual variables.
    fn multiple_tree_fixed_delta<G: Graph, N: BlossomNumber>(
        state: &mut BlossomVState<G, N>,
    ) -> Result<Option<EdgeId>> {
        let mut eps = state.limits.infinity.clone();
        let mut augment_eps = state.limits.infinity.clone();
        let mut augment_edge = None;
        for root in Self::roots(state) {
            let tree = state.arena.nodes[root].tree.expect("root tree");
            eps = eps.min_of(state.arena.trees[tree].accumulated_eps.clone());
            let tree_eps = state.arena.trees[tree].eps.clone();
            let mut outgoing = state.arena.trees[tree].first[0];
            while let Some(tree_edge) = outgoing {
                if let Some(edge) = Self::heap_min_plus_plus(state, tree_edge) {
                    let opposite =
                        state.arena.tree_edges[tree_edge].head[0].expect("outgoing opposite tree");
                    let slack = state.arena.edges[edge].slack.clone()
                        - tree_eps.clone()
                        - state.arena.trees[opposite].eps.clone();
                    // Two unrelated trees: the slack can be odd for integers. Rounding down keeps
                    // the duals feasible; if nothing changes, the caller falls back to the
                    // connected components, which always make progress.
                    eps = eps.min_of(slack.clone().half_floor());
                    if slack < augment_eps {
                        augment_eps = slack;
                        augment_edge = Some(edge);
                    }
                }
                outgoing = state.arena.tree_edges[tree_edge].next[0];
            }
        }
        Self::require_finite_progress(state, &eps)?;
        for root in Self::roots(state) {
            let tree = state.arena.nodes[root].tree.expect("root tree");
            state.arena.trees[tree].accumulated_eps = eps.clone();
        }
        Ok((augment_eps <= eps.double())
            .then_some(augment_edge)
            .flatten())
    }

    fn update_connected_components<G: Graph, N: BlossomNumber>(
        state: &mut BlossomVState<G, N>,
    ) -> Result<Option<EdgeId>> {
        let roots = Self::roots(state);
        for root in &roots {
            let tree = state.arena.nodes[*root].tree.expect("root tree");
            state.arena.trees[tree].next_tree = None;
        }
        let mut augment_edge = None;
        let mut augment_eps = state.limits.infinity.clone();
        for root in roots {
            let start_tree = state.arena.nodes[root].tree.expect("root tree");
            if state.arena.trees[start_tree].next_tree.is_some() {
                continue;
            }
            let mut eps = state.arena.trees[start_tree].accumulated_eps.clone();
            state.arena.trees[start_tree].next_tree = Some(start_tree);
            let mut component_last = start_tree;
            let mut current_tree = start_tree;
            loop {
                for (tree_edge, direction) in state.arena.tree_edges(current_tree) {
                    let opposite =
                        state.arena.tree_edges[tree_edge].head[direction].expect("opposite tree");
                    let reverse = 1 - direction;
                    let plus_plus_eps =
                        if let Some(edge) = Self::heap_min_plus_plus(state, tree_edge) {
                            let value = state.arena.edges[edge].slack.clone()
                                - state.arena.trees[current_tree].eps.clone()
                                - state.arena.trees[opposite].eps.clone();
                            if value < augment_eps {
                                augment_eps = value.clone();
                                augment_edge = Some(edge);
                            }
                            value
                        } else {
                            state.limits.infinity.clone()
                        };
                    if state.arena.trees[opposite].next_tree.is_some()
                        && state.arena.trees[opposite].next_tree != Some(PROCESSED_TREE)
                    {
                        eps = eps.min_of(plus_plus_eps.half());
                        continue;
                    }

                    let mut plus_minus_eps = [(); 2].map(|()| state.limits.infinity.clone());
                    if let Some(edge) = Self::heap_min_plus_minus(state, tree_edge, direction) {
                        plus_minus_eps[direction] = state.arena.edges[edge].slack.clone()
                            - state.arena.trees[current_tree].eps.clone()
                            + state.arena.trees[opposite].eps.clone();
                    }
                    if let Some(edge) = Self::heap_min_plus_minus(state, tree_edge, reverse) {
                        plus_minus_eps[reverse] = state.arena.edges[edge].slack.clone()
                            - state.arena.trees[opposite].eps.clone()
                            + state.arena.trees[current_tree].eps.clone();
                    }
                    let opposite_eps =
                        if state.arena.trees[opposite].next_tree == Some(PROCESSED_TREE) {
                            state.arena.trees[opposite].accumulated_eps.clone()
                        } else if plus_minus_eps[0] > N::zero() && plus_minus_eps[1] > N::zero() {
                            N::zero()
                        } else {
                            state.arena.trees[component_last].next_tree = Some(opposite);
                            component_last = opposite;
                            state.arena.trees[opposite].next_tree = Some(opposite);
                            eps = eps.min_of(state.arena.trees[opposite].accumulated_eps.clone());
                            continue;
                        };
                    eps = eps.min_of(plus_plus_eps - opposite_eps.clone());
                    eps = eps.min_of(plus_minus_eps[direction].clone() + opposite_eps);
                }
                let next = state.arena.trees[current_tree]
                    .next_tree
                    .expect("component link");
                if next == current_tree {
                    break;
                }
                current_tree = next;
            }
            Self::require_finite_progress(state, &eps)?;

            let mut next_tree = start_tree;
            loop {
                current_tree = next_tree;
                next_tree = state.arena.trees[current_tree]
                    .next_tree
                    .expect("component link");
                state.arena.trees[current_tree].next_tree = Some(PROCESSED_TREE);
                state.arena.trees[current_tree].accumulated_eps = eps.clone();
                if current_tree == next_tree {
                    break;
                }
            }
        }
        if let Some(edge) = augment_edge {
            let [Some(a), Some(b)] = state.arena.edges[edge].head else {
                unreachable!("active edge endpoints")
            };
            let tree_a = state.arena.nodes[a].tree.expect("plus node tree");
            let tree_b = state.arena.nodes[b].tree.expect("plus node tree");
            if augment_eps
                - state.arena.trees[tree_a].accumulated_eps.clone()
                - state.arena.trees[tree_b].accumulated_eps.clone()
                <= N::zero()
            {
                return Ok(Some(edge));
            }
        }
        Ok(None)
    }

    fn heap_min_plus_plus<G: Graph, N: BlossomNumber>(
        state: &BlossomVState<G, N>,
        tree_edge: TreeEdgeId,
    ) -> Option<EdgeId> {
        state.arena.tree_edges[tree_edge]
            .plus_plus_edges
            .peek_entry()
            .map(|(_, _, edge)| *edge)
    }

    fn heap_min_plus_minus<G: Graph, N: BlossomNumber>(
        state: &BlossomVState<G, N>,
        tree_edge: TreeEdgeId,
        direction: usize,
    ) -> Option<EdgeId> {
        let heap = if direction == 0 {
            &state.arena.tree_edges[tree_edge].plus_minus_edges_1
        } else {
            &state.arena.tree_edges[tree_edge].plus_minus_edges_0
        };
        heap.peek_entry().map(|(_, _, edge)| *edge)
    }

    fn roots<G: Graph, N: BlossomNumber>(state: &BlossomVState<G, N>) -> Vec<usize> {
        let first = state.arena.nodes[state.root_sentinel].tree_sibling_next;
        first
            .into_iter()
            .flat_map(|root| {
                std::iter::successors(Some(root), |&node| {
                    state.arena.nodes[node].tree_sibling_next
                })
            })
            .collect()
    }

    fn require_finite_progress<G: Graph, N: BlossomNumber>(
        state: &BlossomVState<G, N>,
        eps: &N,
    ) -> Result<()> {
        if *eps > state.limits.no_matching_threshold {
            Err(GraphError::Infeasible)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alg::matching::blossom::initializer::BlossomVInitializer;
    use crate::alg::matching::blossom::{BlossomVOptions, DualUpdateStrategy, InitializationType};
    use crate::graph::{GraphMut, GraphMutExt, UGraph};

    fn graph(edges: &[(i32, i32, f64)]) -> UGraph<i32> {
        let mut graph = UGraph::<i32>::simple().weighted();
        for &(source, target, weight) in edges {
            graph.add_vertex(source);
            graph.add_vertex(target);
            graph.add_weighted_edge(&source, &target, weight).unwrap();
        }
        graph
    }

    fn edge<G: Graph<Vertex = i32>>(
        graph: &G,
        state: &BlossomVState<G, f64>,
        a: i32,
        b: i32,
    ) -> EdgeId {
        state
            .graph_edges
            .iter()
            .position(|edge| {
                let source = graph.edge_source(edge).unwrap();
                let target = graph.edge_target(edge).unwrap();
                (*source, *target) == (a, b) || (*source, *target) == (b, a)
            })
            .unwrap()
    }

    #[test]
    fn fixed_delta_matches_java_two_edge_case() {
        let graph = graph(&[(1, 2, 5.0), (3, 4, 2.0)]);
        let mut state = BlossomVInitializer::new(&graph)
            .initialize(BlossomVOptions::with_initialization(
                InitializationType::None,
            ))
            .unwrap();
        let e34 = edge(&graph, &state, 3, 4);
        BlossomVPrimalUpdater::augment(&mut state, e34);
        assert!(
            BlossomVDualUpdater::update_duals(
                &mut state,
                DualUpdateStrategy::MultipleTreeFixedDelta,
            )
            .unwrap()
        );
        for root in BlossomVDualUpdater::roots(&state) {
            let tree = state.arena.nodes[root].tree.unwrap();
            assert_eq!(state.arena.trees[tree].eps, 1.5);
        }
    }

    #[test]
    fn single_tree_update_matches_java_path_case() {
        let graph = graph(&[(1, 2, 5.0), (2, 3, 0.0)]);
        let mut state = BlossomVInitializer::new(&graph)
            .initialize(BlossomVOptions::with_initialization(
                InitializationType::None,
            ))
            .unwrap();
        let node1 = state
            .graph_vertices
            .iter()
            .position(|vertex| *vertex == 1)
            .unwrap();
        let tree = state.arena.nodes[node1].tree.unwrap();
        BlossomVDualUpdater::update_duals_single(&mut state, tree).unwrap();
        assert_eq!(state.arena.trees[tree].eps, 5.0);
    }
}
