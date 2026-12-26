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

use super::number::{BlossomLimits, BlossomNumber};
use super::options::BlossomVOptions;
use super::types::BlossomArena;
use crate::graph::Graph;

/// Counters and timings collected by a Blossom V run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BlossomVStatistics {
    pub(crate) shrink_num: usize,
    pub(crate) expand_num: usize,
    pub(crate) grow_num: usize,
    pub(crate) augment_time_ns: u128,
    pub(crate) expand_time_ns: u128,
    pub(crate) shrink_time_ns: u128,
    pub(crate) grow_time_ns: u128,
    pub(crate) dual_updates_time_ns: u128,
}

impl BlossomVStatistics {
    /// Number of shrink operations.
    pub const fn shrink_count(self) -> usize {
        self.shrink_num
    }

    /// Number of expand operations.
    pub const fn expand_count(self) -> usize {
        self.expand_num
    }

    /// Number of grow operations.
    pub const fn grow_count(self) -> usize {
        self.grow_num
    }

    /// Nanoseconds spent augmenting.
    pub const fn augment_time_ns(self) -> u128 {
        self.augment_time_ns
    }

    /// Nanoseconds spent expanding blossoms.
    pub const fn expand_time_ns(self) -> u128 {
        self.expand_time_ns
    }

    /// Nanoseconds spent shrinking blossoms.
    pub const fn shrink_time_ns(self) -> u128 {
        self.shrink_time_ns
    }

    /// Nanoseconds spent growing alternating trees.
    pub const fn grow_time_ns(self) -> u128 {
        self.grow_time_ns
    }

    /// Nanoseconds spent updating dual variables.
    pub const fn dual_updates_time_ns(self) -> u128 {
        self.dual_updates_time_ns
    }
}

pub(crate) struct BlossomVState<G: Graph, N: BlossomNumber> {
    pub(crate) arena: BlossomArena<N>,
    pub(crate) node_num: usize,
    pub(crate) edge_num: usize,
    pub(crate) tree_num: usize,
    pub(crate) removed_num: usize,
    pub(crate) blossom_num: usize,
    pub(crate) statistics: BlossomVStatistics,
    pub(crate) options: BlossomVOptions,
    pub(crate) graph_vertices: Vec<G::Vertex>,
    pub(crate) graph_edges: Vec<G::Edge>,
    pub(crate) min_edge_weight: N,
    pub(crate) limits: BlossomLimits<N>,
    /// The weight of every edge in `graph_edges` as the algorithm sees it: negated for
    /// maximization and doubled for integers.
    pub(crate) weights: Vec<N>,
    pub(crate) root_sentinel: usize,
}
