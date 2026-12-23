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

//! Ports of the `org.jgrapht.alg.clustering` tests: UndirectedModularityMeasurerTest,
//! GirvanNewmanClusteringTest, KSpanningTreeClusteringTest, GreedyModularityAlgorithmTest,
//! NaiveGreedyModularityAlgorithmTest and LabelPropagationClusteringTest (graphs and expectations
//! of the last three extracted from the Java sources into `clustering_data.rs`).

use crate::clustering_data::{Case, GREEDY, LP, NAIVE};
use crate::common::construct_graph;
use jgrapht::alg::clustering::*;
use jgrapht::alg::interfaces::{Clustering, ClusteringAlgorithm};
use jgrapht::*;
use rand::Rng;
use rand::{SeedableRng, rngs::StdRng};
use std::collections::{HashMap, HashSet};

fn set(items: &[i32]) -> HashSet<i32> {
    items.iter().copied().collect()
}

fn sets(items: &[&[i32]]) -> Vec<HashSet<i32>> {
    items.iter().map(|i| set(i)).collect()
}

fn as_sets(c: &Clustering<i32>) -> Vec<HashSet<i32>> {
    c.clusters()
        .iter()
        .map(|s| s.iter().copied().collect())
        .collect()
}

mod undirected_modularity_measurer_test {
    use super::*;

    const EDGES: &[(i32, i32)] = &[
        (0, 1),
        (0, 4),
        (1, 2),
        (1, 3),
        (1, 5),
        (2, 3),
        (2, 4),
        (3, 4),
        (5, 6),
        (5, 7),
        (5, 8),
        (6, 7),
        (7, 8),
    ];

    fn graph(vertices: i32, edges: &[(i32, i32)]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::pseudo().weighted();
        g.add_vertices(0..vertices);
        for (a, b) in edges {
            g.add_edge(a, b).unwrap();
        }
        g
    }

    fn modularity(g: &UGraph<i32>, partitions: &[&[i32]]) -> Result<f64> {
        UndirectedModularityMeasurer::new(g)
            .unwrap()
            .modularity(&sets(partitions))
    }

    #[test]
    fn test_optimal_partition() {
        let g = graph(9, EDGES);
        assert!(
            (modularity(&g, &[&[0, 1, 2, 3, 4], &[5, 6, 7, 8]]).unwrap() - 0.4112426).abs() < 1e-6
        );
    }

    #[test]
    fn test_single() {
        let g = graph(9, EDGES);
        assert!(
            modularity(&g, &[&[0, 1, 2, 3, 4, 5, 6, 7, 8]])
                .unwrap()
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn test_suboptimal() {
        let g = graph(9, EDGES);
        assert!(
            (modularity(&g, &[&[0, 3, 4], &[1, 2, 5, 6, 7, 8]]).unwrap() - 0.118343).abs() < 1e-6
        );
    }

    #[test]
    fn test_negative() {
        let g = graph(9, EDGES);
        let singletons: Vec<Vec<i32>> = [0, 3, 4, 1, 2, 5, 6, 7, 8]
            .iter()
            .map(|v| vec![*v])
            .collect();
        let refs: Vec<&[i32]> = singletons.iter().map(|v| v.as_slice()).collect();
        assert!((modularity(&g, &refs).unwrap() + 0.118343).abs() < 1e-6);
    }

    #[test]
    fn test_24() {
        let edges = [
            (0, 1),
            (0, 2),
            (0, 4),
            (1, 2),
            (2, 3),
            (2, 4),
            (2, 5),
            (2, 8),
            (3, 4),
            (3, 6),
            (5, 6),
            (5, 7),
            (6, 7),
            (8, 9),
            (8, 10),
            (9, 10),
            (9, 11),
            (10, 11),
            (11, 12),
            (12, 13),
            (12, 14),
            (13, 14),
            (13, 15),
            (14, 15),
        ];
        let g = graph(16, &edges);
        let m = modularity(
            &g,
            &[
                &[0, 1, 2, 3, 4],
                &[5, 6, 7],
                &[8, 9, 10, 11],
                &[12, 13, 14, 15],
            ],
        )
        .unwrap();
        assert!((0.565104 - m).abs() < 1e-6);
    }

    #[test]
    fn test_with_invalid_partition() {
        let g = graph(9, EDGES);
        assert!(modularity(&g, &[&[0, 3, 4], &[1, 2, 5, 7, 8, 9]]).is_err());
    }

    #[test]
    fn test_with_self_loops() {
        let mut edges = EDGES.to_vec();
        edges.extend([(4, 4), (7, 7)]);
        let g = graph(9, &edges);
        assert!(
            (modularity(&g, &[&[0, 1, 2, 3, 4], &[5, 6, 7, 8]]).unwrap() - 0.42444444444444446)
                .abs()
                < 1e-6
        );
    }
}

mod girvan_newman_clustering_test {
    use super::*;

    #[test]
    fn test_undirected_graph() {
        let mut g = UGraph::<i32>::simple().weighted();
        construct_graph(
            &mut g,
            &[
                &[1, 2],
                &[1, 3],
                &[2, 3],
                &[3, 7],
                &[4, 6],
                &[4, 5],
                &[5, 6],
                &[6, 7],
                &[7, 8],
                &[8, 9],
                &[8, 12],
                &[9, 10],
                &[9, 11],
                &[12, 13],
                &[12, 14],
                &[10, 11],
                &[13, 14],
            ],
        );
        let c1 = GirvanNewmanClustering::new(&g, 2)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c1.number_clusters(), 2);
        assert_eq!(
            as_sets(&c1),
            sets(&[&[1, 2, 3, 4, 5, 6, 7], &[8, 9, 10, 11, 12, 13, 14]])
        );
        let c2 = GirvanNewmanClustering::new(&g, 6)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(
            as_sets(&c2),
            sets(&[
                &[1, 2, 3],
                &[7],
                &[4, 5, 6],
                &[8],
                &[9, 10, 11],
                &[12, 13, 14]
            ])
        );
        let c3 = GirvanNewmanClustering::new(&g, g.vertex_count())
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c3.number_clusters(), g.vertex_count());
        assert!(GirvanNewmanClustering::new(&g, 0).is_err());
    }
}

mod k_spanning_tree_clustering_test {
    use super::*;

    fn graph(weights: &[f64; 12]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::pseudo().weighted();
        g.add_vertices(0..9);
        let edges = [
            (0, 1),
            (0, 5),
            (1, 2),
            (1, 4),
            (2, 3),
            (3, 4),
            (3, 8),
            (4, 5),
            (4, 7),
            (5, 6),
            (6, 7),
            (7, 8),
        ];
        for ((a, b), w) in edges.iter().zip(weights) {
            let e = g.add_edge(a, b).unwrap().unwrap();
            g.set_edge_weight(&e, *w).unwrap();
        }
        g
    }

    const W1: [f64; 12] = [
        2.0, 1.0, 3.0, 11.0, 4.0, 5.0, 10.0, 6.0, 12.0, 7.0, 8.0, 9.0,
    ];
    const W2: [f64; 12] = [
        2.0, 1.0, 9.0, 11.0, 4.0, 5.0, 10.0, 6.0, 12.0, 7.0, 8.0, 3.0,
    ];

    #[test]
    fn test_1() {
        let c = KSpanningTreeClustering::new(&graph(&W1), 3)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c.number_clusters(), 3);
        assert_eq!(as_sets(&c), sets(&[&[0, 1, 2, 3, 4, 5, 6], &[7], &[8]]));
    }

    #[test]
    fn test_2() {
        let c = KSpanningTreeClustering::new(&graph(&W2), 4)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c.number_clusters(), 4);
        assert_eq!(as_sets(&c), sets(&[&[0, 1, 5], &[2, 3, 4], &[6], &[7, 8]]));
    }

    #[test]
    fn test_one_cluster() {
        let c = KSpanningTreeClustering::new(&graph(&W1), 1)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c.number_clusters(), 1);
    }

    #[test]
    fn test_n_clusters() {
        let c = KSpanningTreeClustering::new(&graph(&W1), 9)
            .unwrap()
            .clustering()
            .unwrap();
        assert_eq!(c.number_clusters(), 9);
    }
}

/// The graph of an extracted case, undirected or directed, as the matching concrete type.
macro_rules! with_graph {
    ($case:expr, |$g:ident| $body:block) => {{
        let case: &Case = $case;
        let ty = GraphType {
            self_loops: case.loops,
            multiple_edges: case.multi,
            weighted: case.weighted,
            ..GraphType::simple()
        };
        if case.directed {
            let mut $g = DiGraph::<i32>::with_graph_type(ty);
            fill(&mut $g, case);
            $body
        } else {
            let mut $g = UGraph::<i32>::with_graph_type(ty);
            fill(&mut $g, case);
            $body
        }
    }};
}

/// Like `with_graph!` for algorithms that only accept undirected graphs (their bound is
/// `UndirectedGraph`, so a directed case would not compile).
macro_rules! with_ugraph {
    ($case:expr, |$g:ident| $body:block) => {{
        let case: &Case = $case;
        assert!(
            !case.directed,
            "this algorithm only accepts undirected graphs"
        );
        let ty = GraphType {
            self_loops: case.loops,
            multiple_edges: case.multi,
            weighted: case.weighted,
            ..GraphType::simple()
        };
        let mut $g = UGraph::<i32>::with_graph_type(ty);
        fill(&mut $g, case);
        $body
    }};
}

fn fill<D: graph::Direction>(g: &mut BaseGraph<i32, DefaultEdge, D>, case: &Case) {
    g.add_vertices(case.vertices.iter().copied());
    for (a, b, w) in case.edges {
        let e = g.add_edge(a, b).unwrap().unwrap();
        if let Some(w) = w {
            g.set_edge_weight(&e, *w).unwrap();
        }
    }
}

fn check_case(case: &Case, clustering: &Clustering<i32>) {
    assert_eq!(
        Some(clustering.number_clusters()),
        case.expected_count,
        "{}",
        case.name
    );
    let canon = |v: Vec<HashSet<i32>>| {
        let mut v: Vec<Vec<i32>> = v
            .into_iter()
            .map(|s| {
                let mut x: Vec<i32> = s.into_iter().collect();
                x.sort();
                x
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        canon(as_sets(clustering)),
        canon(sets(case.expected_clusters)),
        "{}",
        case.name
    );
}

mod greedy_modularity_algorithm_test {
    use super::*;

    #[test]
    fn all_cases() {
        for case in GREEDY {
            let c = with_graph!(case, |g| {
                GreedyModularityAlgorithm::new(&g).clustering().unwrap()
            });
            check_case(case, &c);
        }
    }
}

mod naive_greedy_modularity_algorithm_test {
    use super::*;

    #[test]
    fn all_cases() {
        for case in NAIVE {
            let c = with_ugraph!(case, |g| {
                NaiveGreedyModularityAlgorithm::new(&g)
                    .unwrap()
                    .clustering()
                    .unwrap()
            });
            // (the naive algorithm lists communities in its own merge order)
            assert_eq!(
                Some(c.number_clusters()),
                case.expected_count,
                "{}",
                case.name
            );
            let mut got = as_sets(&c);
            let mut want = sets(case.expected_clusters);
            let key = |s: &HashSet<i32>| s.iter().copied().min();
            got.sort_by_key(key);
            want.sort_by_key(key);
            assert_eq!(got, want, "{}", case.name);
        }
    }
}

mod label_propagation_clustering_test {
    use super::*;

    /// Label propagation is randomised, so the clusters depend on the seed. What must hold for
    /// every seed is that the result is a partition of the vertices in which no vertex has a
    /// strictly more frequent label among its neighbours than its own (the stopping condition),
    /// and that vertices without neighbours stay alone.
    #[test]
    fn all_cases() {
        for case in LP {
            for seed in 0..30u64 {
                with_ugraph!(case, |g| {
                    let c = LabelPropagationClustering::new(&g, 0, StdRng::seed_from_u64(seed))
                        .unwrap()
                        .clustering()
                        .unwrap();
                    let sets = as_sets(&c);
                    let mut label = HashMap::new();
                    for (i, s) in sets.iter().enumerate() {
                        for v in s {
                            assert!(label.insert(*v, i).is_none(), "{} seed {seed}", case.name);
                        }
                    }
                    assert_eq!(label.len(), case.vertices.len(), "{}", case.name);
                    for v in g.vertices() {
                        let mut freq: HashMap<usize, usize> = HashMap::new();
                        for u in g.neighbors_of(v) {
                            *freq.entry(label[u]).or_insert(0) += 1;
                        }
                        if freq.is_empty() {
                            assert_eq!(sets[label[v]].len(), 1, "{}", case.name);
                            continue;
                        }
                        let best = freq.values().copied().max().unwrap();
                        let own = freq.get(&label[v]).copied().unwrap_or(0);
                        assert_eq!(own, best, "{} seed {seed} vertex {v}", case.name);
                    }
                });
            }
        }
    }
}

// OverlappingClusteringTest
mod overlapping_clustering_test {
    use super::*;
    use indexmap::IndexSet;

    const FRIENDS: &[(i32, i32)] = &[(0, 2), (0, 3), (0, 4), (1, 0), (3, 4), (3, 5), (4, 5)];

    const SMALL: &[(i32, i32)] = &[
        (0, 1),
        (0, 2),
        (1, 2),
        (1, 3),
        (2, 3),
        (2, 19),
        (3, 4),
        (4, 5),
        (4, 8),
        (5, 8),
        (5, 6),
        (6, 7),
        (7, 8),
        (8, 9),
        (9, 10),
        (9, 11),
        (9, 12),
        (10, 11),
        (12, 13),
        (12, 15),
        (12, 16),
        (13, 15),
        (13, 14),
        (14, 15),
        (16, 19),
        (16, 17),
        (16, 18),
        (17, 19),
        (17, 18),
        (18, 19),
    ];

    const MEDIUM: &[(i32, i32)] = &[
        (0, 1),
        (0, 2),
        (1, 2),
        (1, 3),
        (2, 4),
        (2, 3),
        (2, 5),
        (3, 4),
        (3, 26),
        (5, 6),
        (5, 7),
        (6, 7),
        (7, 8),
        (8, 9),
        (8, 12),
        (9, 10),
        (9, 11),
        (9, 12),
        (10, 11),
        (10, 12),
        (11, 12),
        (11, 13),
        (13, 17),
        (13, 16),
        (13, 14),
        (17, 16),
        (18, 16),
        (15, 16),
        (15, 18),
        (17, 18),
        (14, 16),
        (16, 19),
        (19, 20),
        (19, 21),
        (19, 22),
        (19, 23),
        (20, 21),
        (21, 22),
        (22, 23),
        (23, 24),
        (24, 25),
        (24, 26),
        (24, 27),
        (26, 25),
        (27, 26),
    ];

    fn simple(edges: &[(i32, i32)]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::simple();
        for &(u, v) in edges {
            g.add_edge_with_vertices(u, v).unwrap();
        }
        g
    }

    /// A pseudograph on `0..n` with the given edges, as `testSmallGraph` and `testMediumGraph`
    /// build them.
    fn pseudo(n: i32, edges: &[(i32, i32)]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::pseudo();
        g.add_vertices(0..n);
        for (u, v) in edges {
            g.add_edge(u, v).unwrap();
        }
        g
    }

    /// Sets of sets, so that groups compare in any order.
    fn set_of_sets(groups: &[IndexSet<i32>]) -> HashSet<Vec<i32>> {
        groups
            .iter()
            .map(|group| {
                let mut members: Vec<i32> = group.iter().copied().collect();
                members.sort();
                members
            })
            .collect()
    }

    fn expected(groups: &[&[i32]]) -> HashSet<Vec<i32>> {
        groups
            .iter()
            .map(|group| {
                let mut members = group.to_vec();
                members.sort();
                members
            })
            .collect()
    }

    /// No two clusters are close (|A| - |A ∩ B| <= 1 for the smaller set A), and every vertex
    /// with a neighbour is in a cluster.
    fn assert_stable(g: &UGraph<i32>, clusters: &[IndexSet<i32>]) {
        for (i, a) in clusters.iter().enumerate() {
            for b in &clusters[i + 1..] {
                let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
                assert!(small.len() - small.intersection(large).count() > 1);
            }
        }
        for v in g.vertices_cloned() {
            if g.degree_of(&v) > 0 {
                assert!(clusters.iter().any(|c| c.contains(&v)), "vertex {v}");
            }
        }
    }

    #[test]
    fn test_friendship_groups() {
        let g = simple(FRIENDS);
        let groups = OverlappingClustering::new(&g).friendship_groups().unwrap();
        assert_eq!(groups.len(), 5);
        assert_eq!(
            set_of_sets(&groups),
            expected(&[&[0, 1], &[0, 2], &[0, 3, 4], &[3, 4, 5], &[0, 3, 4, 5]])
        );
    }

    #[test]
    fn test_proper_subset_removal() {
        let g = simple(FRIENDS);
        let groups = OverlappingClustering::new(&g)
            .maximal_friendship_groups()
            .unwrap();
        assert_eq!(groups.len(), 3);
        assert_eq!(
            set_of_sets(&groups),
            expected(&[&[0, 1], &[0, 2], &[0, 3, 4, 5]])
        );
    }

    #[test]
    fn test_small_graph() {
        let g = pseudo(20, SMALL);
        let clustering = OverlappingClustering::new(&g)
            .radius(OverlappingClustering::<UGraph<i32>>::DEFAULT_RADIUS)
            .clustering()
            .unwrap();
        assert_stable(&g, clustering.clusters());
        // JGraphT visits the groups in HashSet order and finds {0, 1, 2, 3, 4},
        // {2, 16, 17, 18, 19}, {4, 5, 6, 7, 8, 9, 12}, {12, 13, 14, 15, 16} and {9, 10, 11};
        // this port visits them in the order found (see STATUS.md)
        assert_eq!(
            set_of_sets(clustering.clusters()),
            expected(&[
                &[0, 1, 2, 3, 4, 19],
                &[16, 17, 18, 19],
                &[4, 5, 6, 7, 8, 9],
                &[12, 13, 14, 15],
                &[9, 10, 11, 12, 16],
            ])
        );
    }

    #[test]
    fn test_medium_graph() {
        let g = pseudo(28, MEDIUM);
        let clustering = OverlappingClustering::new(&g).clustering().unwrap();
        assert_stable(&g, clustering.clusters());
        // JGraphT (HashSet order) finds {5, 6, 7, 8}, {0, 1, 2, 3, 4, 5, 26},
        // {11, 13, 14, 15, 16, 17, 18, 19}, {23, 24, 25, 26, 27}, {19, 20, 21, 22, 23} and
        // {8, 9, 10, 11, 12}
        assert_eq!(
            set_of_sets(clustering.clusters()),
            expected(&[
                &[5, 6, 7, 8],
                &[0, 1, 2, 3, 4, 5, 26],
                &[13, 14, 15, 16, 17, 18, 19],
                &[24, 25, 26, 27],
                &[19, 20, 21, 22, 23, 24],
                &[8, 9, 10, 11, 12, 13],
            ])
        );
    }

    #[test]
    fn test_isolated_vertices_radius_zero_and_directed_graphs() {
        // an isolated vertex has no friendship group and belongs to no cluster
        let mut g = simple(&[(0, 1), (1, 2), (2, 0)]);
        g.add_vertex(3);
        let clustering = OverlappingClustering::new(&g).clustering().unwrap();
        assert_eq!(set_of_sets(clustering.clusters()), expected(&[&[0, 1, 2]]));
        assert_eq!(
            OverlappingClustering::new(&g)
                .radius(0)
                .clustering()
                .unwrap()
                .number_clusters(),
            0
        );

        // directed egonets follow the edges; their components are weakly connected
        let mut d = DiGraph::<i32>::simple();
        for (u, v) in [(0, 1), (0, 2), (2, 1)] {
            d.add_edge_with_vertices(u, v).unwrap();
        }
        let groups = OverlappingClustering::new(&d).friendship_groups().unwrap();
        assert_eq!(set_of_sets(&groups), expected(&[&[0, 1, 2], &[1, 2]]));
    }
}

// LouvainClusteringTest, LeidenClusteringTest and MultilevelCommunityClusteringTest
// (jgrapht/jgrapht#1437). Seeded runs use `StdRng`, so they check properties, not the clusters
// of Java's random stream.
mod multilevel_community_tests {
    use super::*;
    use jgrapht::ParameterRequirement;
    use jgrapht::alg::connectivity::connected_components;
    use jgrapht::generate::named::{self, build};
    use jgrapht::generate::{GnpRandomGraphGenerator, GraphGenerator};
    use std::hash::Hash;

    const SEEDS: [u64; 10] = [1, 2, 3, 5, 8, 13, 21, 34, 55, 89];

    #[derive(Clone, Copy, Debug)]
    enum Algo {
        Louvain,
        Leiden(Quality),
    }

    const LOUVAIN: Algo = Algo::Louvain;
    const LEIDEN: Algo = Algo::Leiden(Quality::Modularity);

    impl Algo {
        fn run<G: UndirectedGraph>(
            self,
            g: &G,
            resolution: f64,
            seed: u64,
        ) -> Result<Clustering<G::Vertex>> {
            let rng = StdRng::seed_from_u64(seed);
            match self {
                Algo::Louvain => LouvainClustering::new(g, resolution, rng)?.clustering(),
                Algo::Leiden(q) => LeidenClustering::new(g, resolution, q, rng)?.clustering(),
            }
        }

        fn ok<G: UndirectedGraph>(
            self,
            g: &G,
            resolution: f64,
            seed: u64,
        ) -> Clustering<G::Vertex> {
            self.run(g, resolution, seed).unwrap()
        }
    }

    /// A pseudograph on the vertices `0..n`, every edge of weight one.
    fn graph(n: i32, edges: &[(i32, i32)]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::pseudo();
        g.add_vertices(0..n);
        for (a, b) in edges {
            g.add_edge(a, b).unwrap();
        }
        g
    }

    /// A weighted pseudograph on the vertices `0..n`.
    fn weighted(n: i32, edges: &[(i32, i32, f64)]) -> UGraph<i32> {
        let mut g = UGraph::<i32>::pseudo().weighted();
        g.add_vertices(0..n);
        for &(a, b, w) in edges {
            let e = g.add_edge(&a, &b).unwrap().unwrap();
            g.set_edge_weight(&e, w).unwrap();
        }
        g
    }

    fn clique(first: i32, size: i32) -> Vec<(i32, i32)> {
        let mut edges = Vec::new();
        for i in 0..size {
            for j in i + 1..size {
                edges.push((first + i, first + j));
            }
        }
        edges
    }

    fn two_triangles() -> UGraph<i32> {
        graph(6, &[(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5), (2, 3)])
    }

    fn two_cliques() -> UGraph<i32> {
        let mut edges = clique(0, 4);
        edges.extend(clique(4, 4));
        edges.push((3, 4));
        graph(8, &edges)
    }

    fn ring_of_cliques(cliques: i32, size: i32) -> UGraph<i32> {
        let mut edges = Vec::new();
        for c in 0..cliques {
            edges.extend(clique(c * size, size));
            edges.push((c * size + size - 1, ((c + 1) % cliques) * size));
        }
        graph(cliques * size, &edges)
    }

    fn karate_club() -> UGraph<usize> {
        build(named::zachary_karate_club())
    }

    fn cluster_sets<V: Clone + Eq + Hash>(c: &Clustering<V>) -> HashSet<Vec<usize>>
    where
        V: Into<i64>,
    {
        c.clusters()
            .iter()
            .map(|s| {
                let mut v: Vec<usize> = s
                    .iter()
                    .map(|x| Into::<i64>::into(x.clone()) as usize)
                    .collect();
                v.sort();
                v
            })
            .collect()
    }

    fn expected(groups: &[&[usize]]) -> HashSet<Vec<usize>> {
        groups.iter().map(|g| g.to_vec()).collect()
    }

    fn modularity<G: UndirectedGraph + IncidenceGraph>(g: &G, c: &Clustering<G::Vertex>) -> f64 {
        let sets: Vec<HashSet<G::Vertex>> = c
            .clusters()
            .iter()
            .map(|s| s.iter().cloned().collect())
            .collect();
        UndirectedModularityMeasurer::new(g)
            .unwrap()
            .modularity(&sets)
            .unwrap()
    }

    fn assert_partition<G: Graph>(g: &G, c: &Clustering<G::Vertex>) {
        let mut seen = HashSet::new();
        for cluster in c.clusters() {
            assert!(!cluster.is_empty(), "empty cluster");
            for v in cluster {
                assert!(seen.insert(v.clone()), "vertex in more than one cluster");
            }
        }
        assert!(seen == g.vertices_cloned().collect::<HashSet<_>>());
    }

    fn singletons<G: Graph>(g: &G) -> Clustering<G::Vertex> {
        Clustering::new(
            g.vertices_cloned()
                .map(|v| std::iter::once(v).collect())
                .collect(),
        )
    }

    fn partition_of(g: &UGraph<i32>, groups: &[&[i32]]) -> Clustering<i32> {
        let mut clusters: Vec<indexmap::IndexSet<i32>> =
            groups.iter().map(|c| c.iter().copied().collect()).collect();
        let covered: HashSet<i32> = groups.iter().flat_map(|c| c.iter().copied()).collect();
        clusters.extend(
            g.vertices_cloned()
                .filter(|v| !covered.contains(v))
                .map(|v| std::iter::once(v).collect()),
        );
        Clustering::new(clusters)
    }

    /// Moves only go to neighbouring communities, so a cluster never joins two components.
    fn assert_no_cluster_spans_components<G: IncidenceGraph>(g: &G, c: &Clustering<G::Vertex>) {
        let components = connected_components(g);
        for cluster in c.clusters() {
            let touching = components
                .iter()
                .filter(|comp| comp.iter().any(|v| cluster.contains(v)))
                .count();
            assert_eq!(touching, 1, "a cluster spans several components");
        }
    }

    fn assert_connected_clusters<G: IncidenceGraph>(g: &G, c: &Clustering<G::Vertex>) {
        for cluster in c.clusters() {
            let sub = AsSubgraph::induced(g, cluster.iter().cloned());
            assert_eq!(connected_components(&sub).len(), 1, "disconnected cluster");
        }
    }

    fn count<G: UndirectedGraph>(a: Algo, g: &G, resolution: f64, seed: u64) -> usize {
        a.ok(g, resolution, seed).number_clusters()
    }

    // ---- LouvainClusteringTest ------------------------------------------------------------

    mod louvain_clustering_test {
        use super::*;

        #[test]
        fn empty_graph_produces_empty_clustering() {
            let g = graph(0, &[]);
            let c = LOUVAIN.ok(&g, 1.0, 17);
            assert_eq!(c.number_clusters(), 0);
            assert!(c.clusters().is_empty());
        }

        #[test]
        fn single_vertex_produces_singleton_cluster() {
            let g = graph(1, &[]);
            let c = LOUVAIN.ok(&g, 1.0, 42);
            assert_eq!(cluster_sets(&c), expected(&[&[0]]));
        }

        #[test]
        fn two_disconnected_vertices_form_separate_clusters() {
            let c = LOUVAIN.ok(&graph(2, &[]), 1.0, 23);
            assert_eq!(cluster_sets(&c), expected(&[&[0], &[1]]));
        }

        #[test]
        fn complete_graph_forms_single_cluster() {
            let c = LOUVAIN.ok(&graph(5, &clique(0, 5)), 1.0, 29);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1, 2, 3, 4]]));
        }

        #[test]
        fn detects_two_dense_cliques() {
            let g = graph(6, &[(0, 1), (0, 2), (1, 2), (3, 4), (3, 5), (4, 5), (2, 3)]);
            let c = LOUVAIN.ok(&g, 1.0, 7);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1, 2], &[3, 4, 5]]));
        }

        #[test]
        fn respects_edge_weights_when_forming_communities() {
            let g = weighted(4, &[(0, 1, 4.0), (1, 2, 0.25), (2, 3, 4.0)]);
            let c = LOUVAIN.ok(&g, 1.0, 5);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1], &[2, 3]]));
        }

        #[test]
        fn resolution_parameter_controls_community_granularity() {
            let g = graph(6, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0)]);
            assert!(count(LOUVAIN, &g, 0.5, 11) <= count(LOUVAIN, &g, 2.0, 11));
        }

        #[test]
        fn deterministic_with_same_seed() {
            let g = graph(6, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0)]);
            assert_eq!(LOUVAIN.ok(&g, 1.0, 31), LOUVAIN.ok(&g, 1.0, 31));
        }

        #[test]
        fn invalid_resolution_is_rejected() {
            let g = graph(1, &[]);
            for r in [0.0, -1.0, f64::NAN] {
                assert!(matches!(
                    LouvainClustering::new(&g, r, StdRng::seed_from_u64(53)),
                    Err(GraphError::InvalidParameter {
                        name: "resolution",
                        requirement: ParameterRequirement::Positive
                    })
                ));
            }
            assert!(matches!(
                LouvainClustering::new(&g, f64::INFINITY, StdRng::seed_from_u64(53)),
                Err(GraphError::InvalidParameter {
                    name: "resolution",
                    requirement: ParameterRequirement::Finite
                })
            ));
        }
    }

    // ---- LeidenClusteringTest -------------------------------------------------------------

    mod leiden_clustering_test {
        use super::*;

        fn n(g: &UGraph<i32>) -> usize {
            LEIDEN.ok(g, 1.0, 42).number_clusters()
        }

        #[test]
        fn test_singleton_edges() {
            assert_eq!(n(&weighted(2, &[])), 2);
        }

        #[test]
        fn test_refinement_on_triangle_plus_isolated() {
            assert_eq!(n(&weighted(4, &[(0, 1, 1.0), (1, 2, 1.0), (2, 0, 1.0)])), 2);
        }

        #[test]
        fn test_empty_graph() {
            assert_eq!(n(&weighted(0, &[])), 0);
        }

        #[test]
        fn test_star_graph() {
            // every partition of a star has non-positive modularity; one cluster is optimal
            let edges: Vec<_> = (1..6).map(|i| (0, i, 1.0)).collect();
            let g = weighted(6, &edges);
            assert_eq!(
                cluster_sets(&LEIDEN.ok(&g, 1.0, 42)),
                expected(&[&[0, 1, 2, 3, 4, 5]])
            );
        }

        #[test]
        fn test_single_vertex() {
            assert_eq!(n(&weighted(1, &[])), 1);
        }

        #[test]
        fn test_self_loops() {
            assert_eq!(n(&weighted(1, &[(0, 0, 5.0)])), 1);
        }

        #[test]
        fn test_complete_graph_single_community() {
            assert_eq!(n(&graph(5, &clique(0, 5))), 1);
        }

        #[test]
        fn test_leiden_fixes_louvain_disconnected_community() {
            assert_eq!(n(&weighted(4, &[(0, 1, 1.0)])), 3);
        }

        #[test]
        fn test_bridge_removal_creates_communities() {
            let c = LEIDEN.ok(&graph(4, &[(0, 1), (2, 3)]), 1.0, 42);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1], &[2, 3]]));
        }

        #[test]
        fn test_two_blocks() {
            let g = graph(
                8,
                &[
                    (0, 1),
                    (1, 2),
                    (2, 3),
                    (3, 0),
                    (4, 5),
                    (5, 6),
                    (6, 7),
                    (7, 4),
                ],
            );
            let c = LEIDEN.ok(&g, 1.0, 42);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1, 2, 3], &[4, 5, 6, 7]]));
        }

        #[test]
        fn test_triangle_pairs() {
            let g = graph(6, &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3)]);
            let c = LEIDEN.ok(&g, 1.0, 42);
            assert_eq!(cluster_sets(&c), expected(&[&[0, 1, 2], &[3, 4, 5]]));
        }

        #[test]
        fn test_disconnected_graph_many_components() {
            let edges: Vec<_> = (0..5).map(|i| (2 * i, 2 * i + 1)).collect();
            let c = LEIDEN.ok(&graph(10, &edges), 1.0, 42);
            let pairs: Vec<Vec<usize>> = (0..5).map(|i| vec![2 * i, 2 * i + 1]).collect();
            assert_eq!(cluster_sets(&c), pairs.into_iter().collect::<HashSet<_>>());
        }

        #[test]
        fn test_random_graph_small() {
            let mut rng = StdRng::seed_from_u64(42);
            let mut edges = Vec::new();
            for i in 0..12 {
                for j in i + 1..12 {
                    if rng.random::<f64>() < 0.15 {
                        edges.push((i, j));
                    }
                }
            }
            let g = graph(12, &edges);
            let c = LEIDEN.ok(&g, 1.0, 42);
            assert_partition(&g, &c);
            assert_no_cluster_spans_components(&g, &c);
            assert!(modularity(&g, &c) >= modularity(&g, &singletons(&g)));
        }

        #[test]
        fn test_weighted_two_communities() {
            let g = weighted(4, &[(0, 1, 5.0), (2, 3, 5.0)]);
            assert_eq!(
                cluster_sets(&LEIDEN.ok(&g, 1.0, 42)),
                expected(&[&[0, 1], &[2, 3]])
            );
        }

        #[test]
        fn test_clique_plus_tail() {
            let mut edges = clique(0, 5);
            edges.push((4, 5));
            let g = graph(6, &edges);
            let c = LEIDEN.ok(&g, 1.0, 42);
            assert_partition(&g, &c);
            // at least as good as the clique alone and as everything together
            assert!(
                modularity(&g, &c)
                    >= modularity(&g, &partition_of(&g, &[&[0, 1, 2, 3, 4]])) - 1e-12
            );
            assert!(modularity(&g, &c) >= -1e-12);
        }

        #[test]
        fn test_weighted_cpm() {
            let g = weighted(6, &[(0, 1, 3.0), (1, 2, 2.0), (3, 4, 3.0), (4, 5, 2.0)]);
            // the two paths are disconnected: no cluster joins them
            let c = Algo::Leiden(Quality::Cpm).ok(&g, 1.0, 42);
            assert_partition(&g, &c);
            assert_no_cluster_spans_components(&g, &c);
            assert_connected_clusters(&g, &c);
            assert!(c.number_clusters() >= 2);
        }

        #[test]
        fn test_no_edges() {
            assert_eq!(n(&weighted(5, &[])), 5);
        }

        #[test]
        fn test_complete_graph_plus_tail() {
            let mut edges = clique(0, 5);
            edges.push((5, 4));
            let g = graph(6, &edges);
            let c = LEIDEN.ok(&g, 1.0, 42);
            assert_partition(&g, &c);
            assert!(
                modularity(&g, &c)
                    >= modularity(&g, &partition_of(&g, &[&[0, 1, 2, 3, 4]])) - 1e-12
            );
            assert!(modularity(&g, &c) >= -1e-12);
        }

        #[test]
        fn test_refinement_splits_disconnected_community() {
            assert_eq!(n(&weighted(4, &[(0, 1, 1.0)])), 3);
        }

        #[test]
        fn test_rejects_invalid_resolution() {
            let g = graph(1, &[]);
            for r in [0.0, f64::NAN, f64::INFINITY] {
                assert!(matches!(
                    LeidenClustering::new(&g, r, Quality::Modularity, StdRng::seed_from_u64(1)),
                    Err(GraphError::InvalidParameter {
                        name: "resolution",
                        ..
                    })
                ));
            }
        }

        #[test]
        fn test_rejects_negative_or_nan_weights() {
            for (w, problem) in [
                (-1.0, WeightProblem::Negative),
                (f64::NAN, WeightProblem::NaN),
                (f64::INFINITY, WeightProblem::NotFinite),
            ] {
                let g = weighted(2, &[(0, 1, w)]);
                for algo in [LOUVAIN, LEIDEN] {
                    assert_eq!(
                        algo.run(&g, 1.0, 1).unwrap_err(),
                        GraphError::InvalidWeight(problem)
                    );
                }
            }
        }

        #[test]
        fn test_leiden_repairs_disconnected_community_from_louvain_example() {
            // two dense cliques joined only by weak ties through node 0, which a dense external
            // community attracts strongly
            let mut edges = Vec::new();
            for (first, w) in [(1, 4.0), (4, 4.0), (7, 6.0)] {
                for (a, b) in clique(first, 3) {
                    edges.push((a, b, w));
                }
            }
            for v in 1..=6 {
                edges.push((0, v, 0.5));
            }
            for v in 7..=9 {
                edges.push((0, v, 8.0));
            }
            let g = weighted(10, &edges);
            for seed in [0, 1, 2, 3, 4, 42, 4242] {
                let c = LEIDEN.ok(&g, 0.1, seed);
                assert_connected_clusters(&g, &c);
                assert!(
                    !c.clusters()
                        .iter()
                        .any(|s| s.contains(&1) && s.contains(&4)),
                    "seed {seed}: the two cliques must not share a community"
                );
            }
        }
    }

    // ---- MultilevelCommunityClusteringTest ------------------------------------------------

    mod multilevel_community_clustering_test {
        use super::*;

        #[test]
        fn test_modularity_of_two_triangles() {
            let g = two_triangles();
            for algo in [LOUVAIN, LEIDEN] {
                let c = algo.ok(&g, 1.0, 42);
                assert_eq!(cluster_sets(&c), expected(&[&[0, 1, 2], &[3, 4, 5]]));
                // 2 * (3/7 - (7/14)^2)
                assert!((modularity(&g, &c) - 5.0 / 14.0).abs() < 1e-12);
            }
        }

        #[test]
        fn test_ring_of_cliques() {
            let g = ring_of_cliques(10, 5);
            for seed in SEEDS {
                for algo in [LOUVAIN, LEIDEN] {
                    let c = algo.ok(&g, 1.0, seed);
                    assert_partition(&g, &c);
                    // a clique per community, or pairs of adjacent cliques, both reach this
                    assert!(modularity(&g, &c) > 0.8, "{algo:?} seed {seed}");
                }
            }
        }

        #[test]
        fn test_karate_club_modularity_leiden() {
            let g = karate_club();
            assert_eq!(g.vertex_count(), 34);
            for seed in SEEDS {
                let c = LEIDEN.ok(&g, 1.0, seed);
                assert_partition(&g, &c);
                // 0.4198 is the optimal modularity of the karate club
                assert!(
                    (modularity(&g, &c) - 0.4198).abs() < 1e-4,
                    "seed {seed}: {}",
                    modularity(&g, &c)
                );
            }
        }

        #[test]
        fn test_karate_club_modularity_louvain() {
            let g = karate_club();
            let mut best = 0.0f64;
            for seed in SEEDS {
                let c = LOUVAIN.ok(&g, 1.0, seed);
                assert_partition(&g, &c);
                let q = modularity(&g, &c);
                // a single Louvain run may end in a local optimum
                assert!(q > 0.38 && q < 0.4199, "seed {seed}: {q}");
                best = best.max(q);
            }
            assert!(best > 0.41, "best modularity {best}");
        }

        #[test]
        fn test_leiden_communities_are_connected_on_random_graphs() {
            for seed in SEEDS {
                for p in [0.02, 0.05, 0.1] {
                    let mut g = UGraph::<usize>::simple();
                    GnpRandomGraphGenerator::new(150, p, StdRng::seed_from_u64(seed), false)
                        .unwrap()
                        .generate_indexed(&mut g)
                        .unwrap();
                    for (quality, resolution) in [(Quality::Modularity, 1.0), (Quality::Cpm, 0.1)] {
                        let c = Algo::Leiden(quality).ok(&g, resolution, seed);
                        assert_partition(&g, &c);
                        assert_connected_clusters(&g, &c);
                    }
                }
            }
        }

        #[test]
        fn test_leiden_is_at_least_as_good_as_greedy_modularity_on_karate_club() {
            let g = karate_club();
            let greedy = modularity(
                &g,
                &GreedyModularityAlgorithm::new(&g).clustering().unwrap(),
            );
            let leiden = modularity(&g, &LEIDEN.ok(&g, 1.0, 7));
            assert!(leiden >= greedy - 1e-9, "{leiden} < {greedy}");
        }

        #[test]
        fn test_self_loops_do_not_change_structure() {
            let mut g = two_cliques();
            for v in 0..8 {
                g.add_edge(&v, &v).unwrap();
                g.add_edge(&v, &v).unwrap();
            }
            for seed in SEEDS {
                for algo in [LOUVAIN, LEIDEN] {
                    let c = algo.ok(&g, 1.0, seed);
                    assert_eq!(
                        cluster_sets(&c),
                        expected(&[&[0, 1, 2, 3], &[4, 5, 6, 7]]),
                        "{algo:?} seed {seed}"
                    );
                }
            }
        }

        #[test]
        fn test_multiple_edges_are_summed() {
            // a double edge behaves like a single edge of weight two
            let triangles = [(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5)];
            let mut multi = graph(6, &[(2, 3)]);
            let mut wedges: Vec<(i32, i32, f64)> = vec![(2, 3, 1.0)];
            for (a, b) in triangles {
                multi.add_edge(&a, &b).unwrap();
                multi.add_edge(&a, &b).unwrap();
                wedges.push((a, b, 2.0));
            }
            let w = weighted(6, &wedges);
            let a = LEIDEN.ok(&multi, 1.0, 3);
            let b = LEIDEN.ok(&w, 1.0, 3);
            assert_eq!(cluster_sets(&a), cluster_sets(&b));
            assert_eq!(a.number_clusters(), 2);
        }

        #[test]
        fn test_cpm_respects_density_threshold() {
            let g = two_cliques();
            let cpm = Algo::Leiden(Quality::Cpm);
            // cliques have density 1, the union has density 13/28
            assert_eq!(count(cpm, &g, 0.5, 1), 2);
            // very low threshold: everything is worth merging
            assert_eq!(count(cpm, &g, 0.01, 1), 1);
            // threshold above any possible density: singletons only
            assert_eq!(count(cpm, &g, 2.0, 1), 8);
        }

        #[test]
        fn test_cpm_does_not_depend_on_degree() {
            // a star: under CPM a pair joined by an edge has density 1 and stays together
            // whatever the degrees are, but with threshold 0.9 only one leaf joins the hub
            let edges: Vec<_> = (1..12).map(|i| (0, i)).collect();
            let g = graph(12, &edges);
            let c = Algo::Leiden(Quality::Cpm).ok(&g, 0.9, 1);
            assert_partition(&g, &c);
            assert_eq!(c.clusters().iter().filter(|s| s.len() == 2).count(), 1);
            assert_eq!(c.number_clusters(), 11);
        }

        #[test]
        fn test_zero_weight_edges_do_not_connect() {
            let g = weighted(4, &[(0, 1, 1.0), (2, 3, 1.0), (1, 2, 0.0)]);
            for seed in SEEDS {
                assert_eq!(count(LEIDEN, &g, 1.0, seed), 2);
            }
        }

        #[test]
        fn test_same_seed_gives_same_result() {
            let g = karate_club();
            for algo in [LOUVAIN, LEIDEN] {
                assert_eq!(algo.ok(&g, 1.0, 99), algo.ok(&g, 1.0, 99));
            }
        }

        #[test]
        fn test_higher_resolution_gives_more_communities() {
            let g = karate_club();
            let low = count(LEIDEN, &g, 0.2, 5);
            let high = count(LEIDEN, &g, 3.0, 5);
            assert!(low < high, "{low} >= {high}");
        }

        #[test]
        fn test_clusters_are_listed_by_first_vertex() {
            let g = ring_of_cliques(4, 3);
            for algo in [LOUVAIN, LEIDEN] {
                let c = algo.ok(&g, 1.0, 9);
                let firsts: Vec<usize> = c
                    .clusters()
                    .iter()
                    .map(|s| g.vertices_cloned().position(|v| s.contains(&v)).unwrap())
                    .collect();
                assert!(firsts.windows(2).all(|w| w[0] < w[1]));
            }
        }

        fn random_weighted(seed: u64) -> UGraph<i32> {
            let mut rng = StdRng::seed_from_u64(seed);
            let n = rng.random_range(3..40);
            let edges: Vec<(i32, i32, f64)> = (0..rng.random_range(n / 2..3 * n))
                .map(|_| {
                    (
                        rng.random_range(0..n),
                        rng.random_range(0..n),
                        rng.random_range(1..20) as f64 / 4.0,
                    )
                })
                .collect();
            weighted(n, &edges)
        }

        #[test]
        fn test_random_graphs_give_partitions_that_respect_components_and_beat_singletons() {
            for seed in 0..200 {
                let g = random_weighted(seed);
                for algo in [LOUVAIN, LEIDEN, Algo::Leiden(Quality::Cpm)] {
                    let resolution = if matches!(algo, Algo::Leiden(Quality::Cpm)) {
                        0.3
                    } else {
                        1.0
                    };
                    let c = algo.ok(&g, resolution, seed);
                    assert_partition(&g, &c);
                    assert_no_cluster_spans_components(&g, &c);
                    if !matches!(algo, Algo::Leiden(Quality::Cpm)) {
                        assert!(
                            modularity(&g, &c) >= modularity(&g, &singletons(&g)) - 1e-12,
                            "{algo:?} seed {seed}"
                        );
                    }
                }
                assert_connected_clusters(&g, &LEIDEN.ok(&g, 1.0, seed));
            }
        }

        #[test]
        fn test_scaling_all_weights_by_two_does_not_change_the_clusters() {
            for seed in 0..100 {
                let g = random_weighted(seed);
                let mut doubled = UGraph::<i32>::pseudo().weighted();
                doubled.add_vertices(g.vertices_cloned());
                for e in g.edges_cloned() {
                    let (u, v) = (*g.edge_source(&e).unwrap(), *g.edge_target(&e).unwrap());
                    let id = doubled.add_edge(&u, &v).unwrap().unwrap();
                    doubled.set_edge_weight(&id, 2.0 * g.weight_of(&e)).unwrap();
                }
                for algo in [LOUVAIN, LEIDEN] {
                    assert_eq!(
                        cluster_sets(&algo.ok(&g, 1.0, seed)),
                        cluster_sets(&algo.ok(&doubled, 1.0, seed)),
                        "{algo:?} seed {seed}"
                    );
                }
            }
        }

        fn leiden_with(
            g: &UGraph<i32>,
            seed: u64,
            f: impl FnOnce(
                LeidenClustering<'_, UGraph<i32>, StdRng>,
            ) -> Result<LeidenClustering<'_, UGraph<i32>, StdRng>>,
        ) -> Clustering<i32> {
            let leiden =
                LeidenClustering::new(g, 1.0, Quality::Modularity, StdRng::seed_from_u64(seed))
                    .unwrap();
            f(leiden).unwrap().clustering().unwrap()
        }

        #[test]
        fn test_more_iterations_never_lower_the_quality() {
            // the first iteration uses the same random stream, so a longer run starts from it
            for seed in 0..100 {
                let g = ring_of_cliques(6, 4);
                let g2 = random_weighted(seed);
                for g in [&g, &g2] {
                    let one = modularity(g, &leiden_with(g, seed, |l| l.with_max_iterations(1)));
                    let default = modularity(g, &leiden_with(g, seed, |l| Ok(l)));
                    let exhaustive =
                        modularity(g, &leiden_with(g, seed, |l| l.with_tolerance(0.0)));
                    assert!(default >= one - 1e-9, "seed {seed}: {default} < {one}");
                    assert!(exhaustive >= default - 1e-9 || exhaustive >= one - 1e-9);
                }
            }
        }

        #[test]
        fn test_default_tolerance_stays_close_to_exhaustive_iteration_on_karate_club() {
            let g = karate_club();
            for seed in SEEDS {
                let rng = || StdRng::seed_from_u64(seed);
                let default = LeidenClustering::new(&g, 1.0, Quality::Modularity, rng())
                    .unwrap()
                    .clustering()
                    .unwrap();
                let exhaustive = LeidenClustering::new(&g, 1.0, Quality::Modularity, rng())
                    .unwrap()
                    .with_tolerance(0.0)
                    .unwrap()
                    .clustering()
                    .unwrap();
                assert!(modularity(&g, &exhaustive) - modularity(&g, &default) < 0.01);
                assert!((modularity(&g, &default) - 0.4198).abs() < 1e-4);
            }
        }

        #[test]
        fn test_leiden_options_are_validated() {
            let g = graph(2, &[(0, 1)]);
            let new = || {
                LeidenClustering::new(&g, 1.0, Quality::Modularity, StdRng::seed_from_u64(1))
                    .unwrap()
            };
            assert!(matches!(
                new().with_max_iterations(0),
                Err(GraphError::InvalidParameter {
                    name: "max_iterations",
                    requirement: ParameterRequirement::Positive
                })
            ));
            for t in [-1e-3, f64::NAN, f64::INFINITY] {
                assert!(matches!(
                    new().with_tolerance(t),
                    Err(GraphError::InvalidParameter {
                        name: "tolerance",
                        ..
                    })
                ));
            }
            assert!(new().with_tolerance(0.0).is_ok());
            assert!(new().with_max_iterations(1).is_ok());
        }

        /// A path of 10 000 vertices runs in near-linear time (scaling guard).
        #[test]
        fn test_scaling_on_long_path() {
            let edges: Vec<_> = (0..9_999).map(|i| (i, i + 1)).collect();
            let g = graph(10_000, &edges);
            for algo in [LOUVAIN, LEIDEN] {
                let start = std::time::Instant::now();
                let c = algo.ok(&g, 1.0, 1);
                assert_partition(&g, &c);
                assert!(start.elapsed().as_secs() < 30, "{algo:?} took too long");
            }
        }
    }
}
