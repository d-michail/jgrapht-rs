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

//! Blossom V with integer number types. The duals are checked exactly: together with a perfect
//! matching of tight edges they prove optimality without a second algorithm.

use dashu_int::IBig;
use indexmap::{IndexMap, IndexSet};
use jgrapht::alg::matching::MatchingAlgorithm;
use jgrapht::alg::matching::blossom::{
    BlossomNumber, BlossomVOptions, KolmogorovWeightedMatching, KolmogorovWeightedPerfectMatching,
    ObjectiveSense,
};
use jgrapht::graph::Undirected;
use jgrapht::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

const SENSES: [ObjectiveSense; 2] = [ObjectiveSense::Minimize, ObjectiveSense::Maximize];

/// A graph whose edges are numbered from 0, and its endpoints.
struct Instance {
    graph: UGraph<usize, usize>,
    ends: Vec<(usize, usize)>,
}

fn instance(n: usize, ends: Vec<(usize, usize)>) -> Instance {
    let mut graph =
        BaseGraph::<usize, usize, Undirected>::without_edge_factory(GraphType::pseudograph());
    for vertex in 0..n {
        graph.add_vertex(vertex);
    }
    for (edge, (source, target)) in ends.iter().enumerate() {
        graph.add_edge_with(source, target, edge).unwrap();
    }
    Instance { graph, ends }
}

/// A random pseudograph with loops and parallel edges.
fn random_instance(rng: &mut StdRng, n: usize, m: usize) -> Instance {
    let ends = (0..m)
        .map(|_| (rng.random_range(0..n), rng.random_range(0..n)))
        .collect();
    instance(n, ends)
}

/// Random weights of small, medium and large magnitude; small ones produce many ties.
fn random_weights(rng: &mut StdRng, m: usize, limit: i64) -> Vec<i64> {
    let bound = [1, 3, 20, 1000, limit][rng.random_range(0..5)];
    (0..m).map(|_| rng.random_range(-bound..=bound)).collect()
}

/// The optimal weight by exhaustive search, `None` if there is no (perfect) matching.
fn brute_force(
    instance: &Instance,
    weights: &[i64],
    sense: ObjectiveSense,
    perfect: bool,
) -> Option<i128> {
    let sign = if sense == ObjectiveSense::Maximize {
        1
    } else {
        -1
    };
    let n = instance.graph.vertex_count();
    let mut best: Vec<Option<i128>> = vec![None; 1 << n];
    best[0] = Some(0);
    for mask in 1..1usize << n {
        let first = mask.trailing_zeros() as usize;
        let mut value = if perfect {
            None
        } else {
            best[mask & !(1 << first)]
        };
        for (&(a, b), &weight) in instance.ends.iter().zip(weights) {
            let pair = 1 << a | 1 << b;
            if a != b && a.min(b) == first && mask & pair == pair {
                value = value.max(best[mask & !pair].map(|rest| rest + sign * i128::from(weight)));
            }
        }
        best[mask] = value;
    }
    best[(1 << n) - 1].map(|value| sign * value)
}

/// Checks the matching and the dual solution exactly, in doubled units.
fn assert_certified<N: BlossomNumber + Copy + Into<i128>>(
    instance: &Instance,
    weights: &[N],
    sense: ObjectiveSense,
    algorithm: &mut KolmogorovWeightedPerfectMatching<'_, UGraph<usize, usize>, N>,
) {
    let matching = algorithm.matching().unwrap();
    let mut covered = IndexSet::new();
    for &edge in matching.edges() {
        assert!(covered.insert(instance.ends[edge].0));
        assert!(covered.insert(instance.ends[edge].1));
    }
    assert_eq!(covered.len(), instance.graph.vertex_count());
    let total: i128 = matching
        .edges()
        .iter()
        .map(|&edge| weights[edge].into())
        .sum();
    assert_eq!(algorithm.exact_weight().unwrap().into(), total);
    assert_eq!(algorithm.error().unwrap().into(), 0);
    assert!(algorithm.test_optimality().unwrap());

    let sign = if sense == ObjectiveSense::Maximize {
        -1
    } else {
        1
    };
    let solution = algorithm.dual_solution().unwrap();
    let mut dual_objective = 0;
    for (vertices, &dual) in solution.dual_variables() {
        let dual: i128 = dual.into();
        assert_eq!(vertices.len() % 2, 1);
        assert!(vertices.len() == 1 || sign * dual > 0);
        dual_objective += dual;
    }
    assert_eq!(dual_objective, 2 * total, "strong duality");
    for (edge, (source, target)) in instance.ends.iter().enumerate() {
        if source == target {
            continue;
        }
        let crossing: i128 = solution
            .dual_variables()
            .iter()
            .filter(|(vertices, _)| vertices.contains(source) != vertices.contains(target))
            .map(|(_, &dual)| dual.into())
            .sum();
        let slack = sign * (2 * weights[edge].into() - crossing);
        assert!(slack >= 0, "edge {edge} has slack {slack}");
        assert!(slack == 0 || !matching.edges().contains(&edge));
    }
}

#[test]
fn perfect_matching_agrees_with_brute_force() {
    let mut rng = StdRng::seed_from_u64(1);
    let mut feasible = 0;
    for _ in 0..400 {
        let n = 2 * rng.random_range(0..5usize);
        let m = if n == 0 {
            0
        } else {
            rng.random_range(0..4 * n)
        };
        let instance = random_instance(&mut rng, n, m);
        let weights = random_weights(&mut rng, m, i64::MAX / 64 / n.max(1) as i64);
        let wide: Vec<i128> = weights.iter().map(|&weight| weight.into()).collect();
        for sense in SENSES {
            let expected = brute_force(&instance, &weights, sense, true);
            for options in BlossomVOptions::all_options() {
                let mut narrow = KolmogorovWeightedPerfectMatching::with_weights(
                    &instance.graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap();
                let mut exact = KolmogorovWeightedPerfectMatching::with_weights(
                    &instance.graph,
                    wide.clone(),
                    options,
                    sense,
                )
                .unwrap();
                match expected {
                    Some(expected) => {
                        feasible += 1;
                        assert_eq!(i128::from(narrow.exact_weight().unwrap()), expected);
                        assert_eq!(exact.exact_weight().unwrap(), expected);
                        assert_certified(&instance, &weights, sense, &mut narrow);
                        assert_certified(&instance, &wide, sense, &mut exact);
                    }
                    None => {
                        assert_eq!(narrow.matching().unwrap_err(), GraphError::Infeasible);
                        assert_eq!(exact.matching().unwrap_err(), GraphError::Infeasible);
                    }
                }
            }
        }
    }
    assert!(feasible > 1000, "only {feasible} feasible runs");
}

#[test]
fn larger_perfect_matchings_are_certified() {
    let mut rng = StdRng::seed_from_u64(2);
    for _ in 0..40 {
        let n = 2 * rng.random_range(10..40usize);
        // A hidden perfect matching keeps the instance feasible.
        let mut ends: Vec<_> = (0..n / 2).map(|i| (i, n - 1 - i)).collect();
        for _ in 0..rng.random_range(n..5 * n) {
            ends.push((rng.random_range(0..n), rng.random_range(0..n)));
        }
        let weights = random_weights(&mut rng, ends.len(), i64::MAX / 64 / n as i64);
        let instance = instance(n, ends);
        for sense in SENSES {
            for options in BlossomVOptions::all_options() {
                let mut algorithm = KolmogorovWeightedPerfectMatching::with_weights(
                    &instance.graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap();
                assert_certified(&instance, &weights, sense, &mut algorithm);
            }
        }
    }
}

#[test]
fn integers_agree_with_f64_on_small_weights() {
    let mut rng = StdRng::seed_from_u64(3);
    for _ in 0..100 {
        let n = 2 * rng.random_range(5..20usize);
        let mut ends: Vec<_> = (0..n / 2).map(|i| (i, n - 1 - i)).collect();
        for _ in 0..3 * n {
            ends.push((rng.random_range(0..n), rng.random_range(0..n)));
        }
        let weights = random_weights(&mut rng, ends.len(), 100_000);
        let floats = weights.iter().map(|&weight| weight as f64).collect();
        let instance = instance(n, ends);
        for sense in SENSES {
            let options = BlossomVOptions::default();
            let graph = &instance.graph;
            let mut exact = KolmogorovWeightedPerfectMatching::with_weights(
                graph,
                weights.clone(),
                options,
                sense,
            )
            .unwrap();
            let mut float = KolmogorovWeightedPerfectMatching::with_weights(
                graph,
                Vec::clone(&floats),
                options,
                sense,
            )
            .unwrap();
            assert_eq!(
                exact.matching().unwrap().weight(),
                float.matching().unwrap().weight()
            );
            assert!(float.test_optimality().unwrap());
        }
    }
}

#[test]
fn general_matching_agrees_with_brute_force() {
    let mut rng = StdRng::seed_from_u64(4);
    for _ in 0..200 {
        let n = rng.random_range(1..9usize);
        let m = rng.random_range(0..3 * n);
        let instance = random_instance(&mut rng, n, m);
        let weights = random_weights(&mut rng, m, i64::MAX / 128 / n as i64);
        for sense in SENSES {
            let expected = brute_force(&instance, &weights, sense, false).unwrap();
            for options in BlossomVOptions::all_options() {
                let mut algorithm = KolmogorovWeightedMatching::with_weights(
                    &instance.graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap();
                let matching = algorithm.matching().unwrap();
                let total: i128 = matching
                    .edges()
                    .iter()
                    .map(|&e| i128::from(weights[e]))
                    .sum();
                assert_eq!(total, expected);
                assert_eq!(i128::from(algorithm.exact_weight().unwrap()), expected);
                assert!(algorithm.test_optimality().unwrap());
            }
        }
    }
}

/// Checks the general matching and every condition of its dual solution.
fn assert_general_certified<N: BlossomNumber>(
    instance: &Instance,
    weights: &[IBig],
    sense: ObjectiveSense,
    algorithm: &mut KolmogorovWeightedMatching<'_, UGraph<usize, usize>, N>,
    exact: impl Fn(N) -> IBig,
) {
    let sign = if sense == ObjectiveSense::Maximize {
        IBig::ONE
    } else {
        IBig::NEG_ONE
    };
    let matching = algorithm.matching().unwrap();
    let solution = algorithm.dual_solution().unwrap();
    let scale = &sign * IBig::from(solution.scale());
    let n = instance.graph.vertex_count();

    let mut free = vec![true; n];
    for &edge in matching.edges() {
        let (source, target) = instance.ends[edge];
        assert!(std::mem::take(&mut free[source]) && std::mem::take(&mut free[target]));
    }
    let mut value = vec![IBig::ZERO; n];
    for (&vertex, dual) in solution.vertex_duals() {
        value[vertex] = &sign * exact(dual.clone());
        assert!(value[vertex] > IBig::ZERO && !free[vertex]);
    }
    let blossoms: Vec<_> = solution
        .blossom_duals()
        .iter()
        .map(|(set, dual)| (set, &sign * exact(dual.clone())))
        .collect();
    let mut objective: IBig = value.iter().sum();
    for (set, dual) in &blossoms {
        assert!(set.len() >= 3 && set.len() % 2 == 1 && *dual > IBig::ZERO);
        let inside = |&&edge: &&usize| {
            set.contains(&instance.ends[edge].0) && set.contains(&instance.ends[edge].1)
        };
        assert_eq!(
            matching.edges().iter().filter(inside).count(),
            set.len() / 2
        );
        objective += dual * IBig::from(set.len() / 2);
    }
    for (edge, &(source, target)) in instance.ends.iter().enumerate() {
        if source == target {
            continue;
        }
        let mut slack = &value[source] + &value[target] - &scale * &weights[edge];
        for (set, dual) in &blossoms {
            if set.contains(&source) && set.contains(&target) {
                slack += dual;
            }
        }
        assert!(slack >= IBig::ZERO, "edge {edge} has slack {slack}");
        assert!(slack == IBig::ZERO || !matching.edges().contains(&edge));
    }
    let total: IBig = matching.edges().iter().map(|&edge| &weights[edge]).sum();
    assert_eq!(objective, scale * total, "strong duality");
}

#[test]
fn general_matchings_are_certified() {
    let mut rng = StdRng::seed_from_u64(5);
    let mut blossoms = 0;
    for round in 0..500 {
        let n = if round < 400 {
            rng.random_range(0..10usize)
        } else {
            rng.random_range(20..50)
        };
        let m = if n == 0 {
            0
        } else {
            rng.random_range(0..4 * n)
        };
        let instance = random_instance(&mut rng, n, m);
        let weights = random_weights(&mut rng, m, i64::MAX / 128 / n.max(1) as i64);
        let big: Vec<_> = weights.iter().map(|&weight| IBig::from(weight)).collect();
        let small = weights.iter().all(|weight| weight.abs() <= 1000);
        let graph = &instance.graph;
        for sense in SENSES {
            for options in BlossomVOptions::all_options() {
                let mut narrow = KolmogorovWeightedMatching::with_weights(
                    graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap();
                assert_general_certified(&instance, &big, sense, &mut narrow, IBig::from);
                blossoms += narrow.dual_solution().unwrap().blossom_duals().len();

                let wide = weights.iter().map(|&weight| i128::from(weight)).collect();
                let mut wide =
                    KolmogorovWeightedMatching::with_weights(graph, wide, options, sense).unwrap();
                assert_general_certified(&instance, &big, sense, &mut wide, IBig::from);

                if small {
                    // For small integer weights an `f64` run makes no rounding errors: its values
                    // are halved a few times, so they are multiples of a power of two.
                    const UNIT: i64 = 1 << 32;
                    let floats = weights.iter().map(|&weight| weight as f64).collect();
                    let scaled: Vec<_> = big.iter().map(|weight| weight * UNIT).collect();
                    let mut float =
                        KolmogorovWeightedMatching::with_weights(graph, floats, options, sense)
                            .unwrap();
                    assert_general_certified(&instance, &scaled, sense, &mut float, |dual: f64| {
                        let dual = dual * UNIT as f64;
                        assert_eq!(dual.fract(), 0.0);
                        IBig::from(dual as i128)
                    });
                }
            }
        }
    }
    assert!(blossoms > 1000, "only {blossoms} blossoms");
}

/// Runs with big integers take the same steps as with `i64`, so even the dual solutions are equal. With a
/// factor for the weights the steps can differ, because odd slacks are rounded, and the dual solution
/// is checked instead.
#[test]
fn big_integers_agree_with_i64() {
    let mut rng = StdRng::seed_from_u64(6);
    let (mut feasible, mut infeasible) = (0, 0);
    for round in 0..300 {
        let n = if round < 240 {
            rng.random_range(1..10usize)
        } else {
            2 * rng.random_range(10..25usize)
        };
        let m = rng.random_range(0..4 * n);
        let instance = random_instance(&mut rng, n, m);
        let graph = &instance.graph;
        let weights = random_weights(&mut rng, m, i64::MAX / 128 / n as i64);
        // Far below and far above the range of `i128`.
        let factor = [IBig::ONE, (IBig::ONE << 1000) + IBig::ONE][round % 2].clone();
        let big: Vec<_> = weights.iter().map(|&w| IBig::from(w) * &factor).collect();
        for sense in SENSES {
            for options in BlossomVOptions::all_options() {
                let mut narrow = KolmogorovWeightedMatching::with_weights(
                    graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap();
                let mut wide =
                    KolmogorovWeightedMatching::with_weights(graph, big.clone(), options, sense)
                        .unwrap();
                assert_eq!(
                    narrow.matching().unwrap().edges(),
                    wide.matching().unwrap().edges()
                );
                assert_eq!(
                    IBig::from(narrow.exact_weight().unwrap()) * &factor,
                    wide.exact_weight().unwrap()
                );
                assert!(wide.test_optimality().unwrap());
                assert_general_certified(&instance, &big, sense, &mut wide, |dual| dual);
                let (narrow, wide) = (
                    narrow.dual_solution().unwrap(),
                    wide.dual_solution().unwrap(),
                );
                if factor == IBig::ONE {
                    let vertices = narrow.vertex_duals().iter();
                    assert_eq!(
                        vertices
                            .map(|(&v, &u)| (v, IBig::from(u)))
                            .collect::<IndexMap<_, _>>(),
                        *wide.vertex_duals()
                    );
                    let blossoms = narrow.blossom_duals().iter();
                    assert!(
                        blossoms
                            .map(|(set, &dual)| (set, IBig::from(dual)))
                            .eq(wide.blossom_duals().iter().map(|(set, z)| (set, z.clone())))
                    );
                }

                if n % 2 == 1 {
                    continue;
                }
                let narrow = KolmogorovWeightedPerfectMatching::with_weights(
                    graph,
                    weights.clone(),
                    options,
                    sense,
                )
                .unwrap()
                .exact_weight();
                let wide = KolmogorovWeightedPerfectMatching::with_weights(
                    graph,
                    big.clone(),
                    options,
                    sense,
                )
                .unwrap()
                .exact_weight();
                match narrow {
                    Ok(_) => feasible += 1,
                    Err(_) => infeasible += 1,
                }
                assert_eq!(narrow.map(|weight| IBig::from(weight) * &factor), wide);
            }
        }
    }
    assert!(feasible > 500 && infeasible > 500);
}

#[test]
fn dual_solution_of_a_triangle() {
    // The blossom is needed: without it the vertices would prove no less than 3/2 of the weight.
    let instance = instance(3, vec![(0, 1), (1, 2), (2, 0)]);
    for (sense, weight) in [
        (ObjectiveSense::Maximize, 5_i64),
        (ObjectiveSense::Minimize, -5),
    ] {
        let mut algorithm = KolmogorovWeightedMatching::with_weights(
            &instance.graph,
            vec![weight; 3],
            BlossomVOptions::default(),
            sense,
        )
        .unwrap();
        let solution = algorithm.dual_solution().unwrap();
        assert_eq!(solution.scale(), 4);
        assert!(solution.vertex_duals().is_empty());
        let (set, &dual) = solution.blossom_duals().first().unwrap();
        assert_eq!((set.len(), dual), (3, 4 * weight));
    }
}

#[test]
fn differences_below_the_f64_resolution_matter() {
    // A 4-cycle whose two perfect matchings differ by one.
    let instance = instance(4, vec![(0, 1), (1, 2), (2, 3), (3, 0)]);
    let big = 1_i64 << 54;
    assert_eq!((big + 1) as f64, big as f64);
    let weights = vec![big, big, 0, 1];
    for (sense, expected) in [
        (ObjectiveSense::Minimize, big),
        (ObjectiveSense::Maximize, big + 1),
    ] {
        for options in BlossomVOptions::all_options() {
            let mut algorithm = KolmogorovWeightedPerfectMatching::with_weights(
                &instance.graph,
                weights.clone(),
                options,
                sense,
            )
            .unwrap();
            assert_eq!(algorithm.exact_weight().unwrap(), expected);
        }
    }
}

#[test]
fn unusable_weights_are_rejected() {
    fn perfect<N: BlossomNumber>(weights: Vec<N>) -> Option<GraphError> {
        let graph = instance(2, vec![(0, 1)]).graph;
        let (options, sense) = (BlossomVOptions::default(), ObjectiveSense::Minimize);
        KolmogorovWeightedPerfectMatching::with_weights(&graph, weights, options, sense).err()
    }
    fn general<N: BlossomNumber>(weights: Vec<N>) -> Option<GraphError> {
        let graph = instance(2, vec![(0, 1)]).graph;
        let (options, sense) = (BlossomVOptions::default(), ObjectiveSense::Maximize);
        KolmogorovWeightedMatching::with_weights(&graph, weights, options, sense).err()
    }

    assert_eq!(perfect(vec![i64::MAX / 128]), None);
    assert_eq!(general(vec![i64::MAX / 256]), None);
    for error in [
        perfect(vec![i64::MAX / 128 + 1]),
        perfect(vec![i64::MIN]),
        perfect(vec![i128::MIN]),
        general(vec![i64::MAX / 256 + 1]),
    ] {
        assert!(matches!(error, Some(GraphError::Overflow(_))));
    }
    for error in [perfect(vec![f64::NAN]), general(vec![f64::INFINITY])] {
        assert_eq!(
            error,
            Some(GraphError::InvalidWeight(WeightProblem::NotFinite))
        );
    }
    for error in [perfect(Vec::<i64>::new()), general(vec![1_i64, 2])] {
        assert_eq!(
            error,
            Some(GraphError::InvalidParameter {
                name: "weights",
                requirement: ParameterRequirement::Exactly(1),
            })
        );
    }
}
