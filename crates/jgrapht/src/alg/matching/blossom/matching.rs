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

use super::perfect::check_weight_count;
use super::{BlossomNumber, BlossomVOptions, KolmogorovWeightedPerfectMatching, ObjectiveSense};
use crate::GraphType;
use crate::alg::matching::{Matching, MatchingAlgorithm};
use crate::error::{GraphError, Result};
use crate::graph::UndirectedGraph;
use crate::graph::{BaseGraph, Graph, GraphExt, GraphMut, UGraph, Undirected};
use indexmap::IndexSet;
use std::borrow::Borrow;

/// This class computes weighted matchings in general graphs. Depending on the constructor parameter
/// the weight of the resulting matching is maximized or minimized. If maximum of minimum weight
/// *perfect* algorithm is needed, see `KolmogorovWeightedPerfectMatching`.
///
/// This class reduces both maximum and minimum weight matching problems to the maximum and minimum
/// weight perfect matching problems correspondingly. See `KolmogorovWeightedPerfectMatching`
/// for relative definitions and algorithm description
///
/// # Rust notes
///
/// Kolmogorov's reduction of general weighted matching to weighted perfect matching.
pub struct KolmogorovWeightedMatching<'g, G: Graph, N: BlossomNumber = f64> {
    graph: &'g G,
    /// The weight of every edge in the iteration order of the graph.
    weights: Vec<N>,
    options: BlossomVOptions,
    objective_sense: ObjectiveSense,
    matching: Option<Matching<G::Vertex, G::Edge>>,
    exact_weight: Option<N>,
    error: Option<N>,
}

impl<'g, G: UndirectedGraph> KolmogorovWeightedMatching<'g, G, f64> {
    /// Constructs a maximum-weight matching algorithm with default Blossom V options.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn new(graph: &'g G) -> Result<Self> {
        Self::with_options_and_objective(
            graph,
            BlossomVOptions::default(),
            ObjectiveSense::Maximize,
        )
    }

    /// Constructs an algorithm with default options and the requested objective.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn with_objective(graph: &'g G, objective_sense: ObjectiveSense) -> Result<Self> {
        Self::with_options_and_objective(graph, BlossomVOptions::default(), objective_sense)
    }

    /// Constructs a maximum-weight matching algorithm with custom Blossom V options.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn with_options(graph: &'g G, options: BlossomVOptions) -> Result<Self> {
        Self::with_options_and_objective(graph, options, ObjectiveSense::Maximize)
    }

    /// Constructs an algorithm with custom options and objective.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn with_options_and_objective(
        graph: &'g G,
        options: BlossomVOptions,
        objective_sense: ObjectiveSense,
    ) -> Result<Self> {
        let weights = graph
            .edges()
            .map(|edge| graph.weight_of(edge.borrow()))
            .collect();
        Ok(Self::with_unchecked_weights(
            graph,
            weights,
            options,
            objective_sense,
        ))
    }
}

impl<'g, G: UndirectedGraph, N: BlossomNumber> KolmogorovWeightedMatching<'g, G, N> {
    /// Constructs an algorithm that ignores the weights stored in the graph and uses `weights`
    /// instead, one for every edge in the iteration order of [`Graph::edges`].
    ///
    /// This is the entry point for exact computations with an integer number type, see
    /// [`BlossomNumber`] for the range of the weights; the reduction doubles the number of
    /// vertices, which halves that range. Read the weight of the matching with
    /// [`Self::exact_weight`]: [`Matching::weight`] is an `f64` and can be rounded.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidParameter`] if the number of weights differs from the number of
    /// edges, [`GraphError::InvalidWeight`] if a weight is not finite, and
    /// [`GraphError::Overflow`] if an integer weight is too large for the number type.
    pub fn with_weights(
        graph: &'g G,
        weights: Vec<N>,
        options: BlossomVOptions,
        objective_sense: ObjectiveSense,
    ) -> Result<Self> {
        check_weight_count(graph, &weights)?;
        N::check_weights(&weights, 2 * graph.vertex_count())?;
        Ok(Self::with_unchecked_weights(
            graph,
            weights,
            options,
            objective_sense,
        ))
    }

    fn with_unchecked_weights(
        graph: &'g G,
        weights: Vec<N>,
        options: BlossomVOptions,
        objective_sense: ObjectiveSense,
    ) -> Self {
        Self {
            graph,
            weights,
            options,
            objective_sense,
            matching: None,
            exact_weight: None,
            error: None,
        }
    }

    /// The total weight of the computed matching, in the number type of the computation.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn exact_weight(&mut self) -> Result<N> {
        self.compute()?;
        self.exact_weight
            .ok_or(GraphError::Internal("the computed weight is missing"))
    }

    /// Returns whether the reduced perfect matching satisfies the optimality conditions.
    ///
    /// # Errors
    ///
    /// Errors of the graph operations it performs are propagated.
    pub fn test_optimality(&mut self) -> Result<bool> {
        Ok(self.error()? <= N::epsilon())
    }

    /// Returns the numerical optimality error of the reduced perfect matching.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::Internal`](crate::GraphError::Internal) if an internal invariant of the library is broken (a bug).
    /// Errors of the graph operations it performs are propagated.
    pub fn error(&mut self) -> Result<N> {
        self.compute()?;
        self.error
            .ok_or(crate::GraphError::Internal("the computed error is missing"))
    }

    fn compute(&mut self) -> Result<()> {
        if self.matching.is_some() {
            return Ok(());
        }

        let vertices: Vec<_> = self.graph.vertices_cloned().collect();
        let original_edges: Vec<_> = self.graph.edges_cloned().collect();
        let n = vertices.len();
        let graph_type = GraphType::multigraph();
        let mut augmented: UGraph<usize, usize> =
            BaseGraph::<usize, usize, Undirected>::without_edge_factory(graph_type);
        for vertex in 0..2 * n {
            augmented.add_vertex(vertex);
        }

        let position: std::collections::HashMap<&G::Vertex, usize> = vertices
            .iter()
            .enumerate()
            .map(|(index, vertex)| (vertex, index))
            .collect();
        let endpoint = |edge: &G::Edge| {
            let source = self.graph.edge_source(edge).expect("edge source");
            let target = self.graph.edge_target(edge).expect("edge target");
            (position[source], position[target])
        };

        let mut weights = Vec::with_capacity(2 * original_edges.len() + n);
        let mut next_edge = 0;
        for (edge, &weight) in original_edges.iter().zip(&self.weights) {
            let (source, target) = endpoint(edge);
            if source == target {
                continue;
            }
            augmented.add_edge_with(&source, &target, next_edge)?;
            weights.push(weight);
            next_edge += 1;
        }
        for vertex in 0..n {
            augmented.add_edge_with(&vertex, &(n + vertex), next_edge)?;
            weights.push(N::zero());
            next_edge += 1;
        }
        let original_start = next_edge;
        let mut original_by_internal = Vec::new();
        for (edge, &weight) in original_edges.iter().zip(&self.weights) {
            let (source, target) = endpoint(edge);
            if source == target {
                continue;
            }
            augmented.add_edge_with(&(n + source), &(n + target), next_edge)?;
            weights.push(weight);
            original_by_internal.push(edge.clone());
            next_edge += 1;
        }

        let mut perfect = KolmogorovWeightedPerfectMatching::with_unchecked_weights(
            &augmented,
            weights,
            self.options,
            self.objective_sense,
        )?;
        let reduced = perfect.matching()?;
        let error = perfect.error()?;
        let mut edges = IndexSet::new();
        for internal in reduced.edges() {
            if *internal >= original_start {
                edges.insert(original_by_internal[*internal - original_start].clone());
            }
        }
        // Both copies of the graph carry a matching of the same, optimal weight.
        let weight = perfect.exact_weight()?.half();
        self.matching = Some(Matching::new(self.graph, edges, weight.to_f64()));
        self.exact_weight = Some(weight);
        self.error = Some(error);
        Ok(())
    }
}

impl<G: UndirectedGraph, N: BlossomNumber> MatchingAlgorithm<G::Vertex, G::Edge>
    for KolmogorovWeightedMatching<'_, G, N>
{
    /// Computes and returns a matching of maximum or minimum weight in the `initialGraph`
    /// depending on the goal of the algorithm.
    fn matching(&mut self) -> Result<Matching<G::Vertex, G::Edge>> {
        self.compute()?;
        self.matching.clone().ok_or(crate::GraphError::Internal(
            "the computed matching is missing",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::BLOSSOM_V_EPSILON;
    use super::*;
    use crate::graph::{GraphMutExt, UGraph};

    fn exact_weight(weights: &[Vec<f64>], maximize: bool) -> f64 {
        fn solve(
            weights: &[Vec<f64>],
            mask: usize,
            maximize: bool,
            memo: &mut [Option<f64>],
        ) -> f64 {
            if mask == 0 {
                return 0.0;
            }
            if let Some(value) = memo[mask] {
                return value;
            }
            let first = mask.trailing_zeros() as usize;
            let rest = mask & !(1 << first);
            let mut best = solve(weights, rest, maximize, memo);
            let mut candidates = rest;
            while candidates != 0 {
                let second = candidates.trailing_zeros() as usize;
                candidates &= !(1 << second);
                let value =
                    weights[first][second] + solve(weights, rest & !(1 << second), maximize, memo);
                best = if maximize {
                    best.max(value)
                } else {
                    best.min(value)
                };
            }
            memo[mask] = Some(best);
            best
        }

        let mut memo = vec![None; 1 << weights.len()];
        solve(weights, (1 << weights.len()) - 1, maximize, &mut memo)
    }

    fn exact_sparse_weight(weights: &[Vec<Option<f64>>], maximize: bool) -> f64 {
        fn solve(
            weights: &[Vec<Option<f64>>],
            mask: usize,
            maximize: bool,
            memo: &mut [Option<f64>],
        ) -> f64 {
            if mask == 0 {
                return 0.0;
            }
            if let Some(value) = memo[mask] {
                return value;
            }
            let first = mask.trailing_zeros() as usize;
            let rest = mask & !(1 << first);
            let mut best = solve(weights, rest, maximize, memo);
            let mut candidates = rest;
            while candidates != 0 {
                let second = candidates.trailing_zeros() as usize;
                candidates &= !(1 << second);
                let Some(edge_weight) = weights[first][second] else {
                    continue;
                };
                let value = edge_weight + solve(weights, rest & !(1 << second), maximize, memo);
                best = if maximize {
                    best.max(value)
                } else {
                    best.min(value)
                };
            }
            memo[mask] = Some(best);
            best
        }

        let mut memo = vec![None; 1 << weights.len()];
        solve(weights, (1 << weights.len()) - 1, maximize, &mut memo)
    }

    #[test]
    fn maximum_and_minimum_general_matching() {
        let mut graph = UGraph::<usize>::simple().weighted();
        for vertex in 0..5 {
            graph.add_vertex(vertex);
        }
        graph.add_weighted_edge(&0, &1, 9.0).unwrap();
        graph.add_weighted_edge(&1, &2, 8.0).unwrap();
        graph.add_weighted_edge(&2, &3, -4.0).unwrap();
        graph.add_weighted_edge(&3, &4, -6.0).unwrap();

        let mut maximum = KolmogorovWeightedMatching::new(&graph).unwrap();
        let mut minimum =
            KolmogorovWeightedMatching::with_objective(&graph, ObjectiveSense::Minimize).unwrap();
        assert_eq!(maximum.matching().unwrap().weight(), 9.0);
        assert_eq!(minimum.matching().unwrap().weight(), -6.0);
        assert!(maximum.test_optimality().unwrap());
        assert!(minimum.test_optimality().unwrap());
    }

    #[test]
    fn reduction_matches_exact_solver_for_all_options() {
        for seed in 0..4 {
            let n = 5;
            let mut graph = UGraph::<usize>::simple().weighted();
            let mut weights = vec![vec![0.0; n]; n];
            for vertex in 0..n {
                graph.add_vertex(vertex);
            }
            for source in 0..n {
                for target in source + 1..n {
                    let weight =
                        (((source + 2) * 13 + (target + 7) * 19 + seed * 23) % 31) as f64 - 15.0;
                    weights[source][target] = weight;
                    weights[target][source] = weight;
                    graph.add_weighted_edge(&source, &target, weight).unwrap();
                }
            }
            for options in BlossomVOptions::all_options() {
                for (objective, maximize) in [
                    (ObjectiveSense::Minimize, false),
                    (ObjectiveSense::Maximize, true),
                ] {
                    let mut algorithm = KolmogorovWeightedMatching::with_options_and_objective(
                        &graph, options, objective,
                    )
                    .unwrap();
                    let matching = algorithm.matching().unwrap();
                    assert_eq!(
                        matching.weight(),
                        exact_weight(&weights, maximize),
                        "seed={seed}, options={options}, objective={objective:?}"
                    );
                    let error = algorithm.error().unwrap();
                    assert!(
                        error < BLOSSOM_V_EPSILON,
                        "error={error}, seed={seed}, options={options}, objective={objective:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn sparse_reduction_matches_exact_solver_for_all_options() {
        for seed in 0..10 {
            let n = 7;
            let mut graph = UGraph::<usize>::simple().weighted();
            let mut weights = vec![vec![None; n]; n];
            for vertex in 0..n {
                graph.add_vertex(vertex);
            }
            for source in 0..n {
                for target in source + 1..n {
                    let hash = (source + 3) * 31 + (target + 11) * 47 + seed * 59;
                    if hash % 4 == 0 {
                        continue;
                    }
                    let weight = (hash % 39) as f64 - 19.0;
                    weights[source][target] = Some(weight);
                    weights[target][source] = Some(weight);
                    graph.add_weighted_edge(&source, &target, weight).unwrap();
                }
            }
            for options in BlossomVOptions::all_options() {
                for (objective, maximize) in [
                    (ObjectiveSense::Minimize, false),
                    (ObjectiveSense::Maximize, true),
                ] {
                    let mut algorithm = KolmogorovWeightedMatching::with_options_and_objective(
                        &graph, options, objective,
                    )
                    .unwrap();
                    let matching = algorithm.matching().unwrap();
                    assert_eq!(
                        matching.weight(),
                        exact_sparse_weight(&weights, maximize),
                        "seed={seed}, options={options}, objective={objective:?}"
                    );
                    assert!(algorithm.test_optimality().unwrap());
                }
            }
        }
    }
}
