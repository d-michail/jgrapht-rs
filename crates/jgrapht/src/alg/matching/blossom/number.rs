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

//! The numbers Blossom V computes with.

use super::{BLOSSOM_V_EPSILON, BLOSSOM_V_INFINITY};
use crate::error::{GraphError, Result, WeightProblem};
use std::cmp::Ordering;
use std::fmt::Debug;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

/// A number type Blossom V can run on: `f64`, or a signed integer for exact computations.
///
/// With an integer type the algorithm runs on doubled weights, because the dual variables of a
/// matching with integer weights are half-integral. All slacks and duals are then integers and no
/// tolerance is involved. The duals of such a run are therefore reported in doubled units too, see
/// [`BlossomNumber::DOUBLES_WEIGHTS`]. For a graph with `n` vertices the absolute value of every
/// weight may be at most `MAX / (64 n)`, where `MAX` is the maximum of the type; larger weights are
/// rejected, because an intermediate value could overflow.
pub trait BlossomNumber:
    Copy
    + Debug
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + AddAssign
    + SubAssign
    + Neg<Output = Self>
    + sealed::Sealed
{
    /// Whether the algorithm doubles the weights (integer types) or not (`f64`).
    const DOUBLES_WEIGHTS: bool;

    /// The additive identity.
    fn zero() -> Self;

    /// The value standing for an unbounded dual change.
    fn infinity() -> Self;

    /// A dual change above which the instance has no perfect matching.
    fn no_matching_threshold() -> Self;

    /// The smallest dual change which counts as progress: a tolerance for `f64`, zero for integers.
    fn epsilon() -> Self;

    /// Twice the value.
    fn double(self) -> Self;

    /// Half of the value. For integers the value must be even; the algorithm uses this only where
    /// that is guaranteed: the vertices in the trees of one connected component of tight edges
    /// have duals of the same parity, so the slack of an edge between two of them is even.
    fn half(self) -> Self;

    /// Half of the value, rounded down for integers.
    fn half_floor(self) -> Self;

    /// The absolute value.
    fn abs(self) -> Self;

    /// A total order, used to order heap keys.
    fn total_cmp(&self, other: &Self) -> Ordering;

    /// The smaller of the two values.
    fn min_of(self, other: Self) -> Self {
        if other < self { other } else { self }
    }

    /// Checks that the algorithm can run with the weights on a graph with `vertex_count` vertices.
    ///
    /// # Errors
    ///
    /// Returns [`GraphError::InvalidWeight`] if a weight is not finite, and
    /// [`GraphError::Overflow`] if a weight is so large that an integer computation could overflow.
    fn check_weights(weights: &[Self], vertex_count: usize) -> Result<()>;

    /// The value as an `f64`, for statistics and the `f64` interface.
    fn to_f64(self) -> f64;
}

mod sealed {
    pub trait Sealed {}
}

impl sealed::Sealed for f64 {}

impl BlossomNumber for f64 {
    const DOUBLES_WEIGHTS: bool = false;

    fn zero() -> Self {
        0.0
    }

    fn infinity() -> Self {
        BLOSSOM_V_INFINITY
    }

    fn no_matching_threshold() -> Self {
        1e10
    }

    fn epsilon() -> Self {
        BLOSSOM_V_EPSILON
    }

    fn double(self) -> Self {
        2.0 * self
    }

    fn half(self) -> Self {
        self / 2.0
    }

    fn half_floor(self) -> Self {
        self / 2.0
    }

    fn abs(self) -> Self {
        f64::abs(self)
    }

    fn total_cmp(&self, other: &Self) -> Ordering {
        f64::total_cmp(self, other)
    }

    fn min_of(self, other: Self) -> Self {
        self.min(other)
    }

    fn check_weights(weights: &[Self], _vertex_count: usize) -> Result<()> {
        if weights.iter().all(|weight| weight.is_finite()) {
            Ok(())
        } else {
            Err(GraphError::InvalidWeight(WeightProblem::NotFinite))
        }
    }

    fn to_f64(self) -> f64 {
        self
    }
}

macro_rules! integer_number {
    ($($t:ty),*) => {$(
        impl sealed::Sealed for $t {}

        impl BlossomNumber for $t {
            const DOUBLES_WEIGHTS: bool = true;

            fn zero() -> Self {
                0
            }

            fn infinity() -> Self {
                // Even, because the algorithm halves it.
                <$t>::MAX / 4 - 1
            }

            fn no_matching_threshold() -> Self {
                // Well below half of `infinity`, because the algorithm compares that half too.
                <$t>::MAX / 16
            }

            fn epsilon() -> Self {
                0
            }

            fn double(self) -> Self {
                2 * self
            }

            fn half(self) -> Self {
                debug_assert!(self % 2 == 0, "an odd slack breaks the integrality of Blossom V");
                self / 2
            }

            fn half_floor(self) -> Self {
                self.div_euclid(2)
            }

            fn abs(self) -> Self {
                <$t>::abs(self)
            }

            fn total_cmp(&self, other: &Self) -> Ordering {
                self.cmp(other)
            }

            fn check_weights(weights: &[Self], vertex_count: usize) -> Result<()> {
                // A slack is at most 2 (max - min) <= 4 max |w|, and a dual at most the sum of the
                // slacks on an alternating path, that is `n` slacks. With this limit it is
                // at most MAX / 16, the `no_matching_threshold`.
                let limit = <$t>::try_from(vertex_count.max(1))
                    .map_or(0, |count| <$t>::MAX / 64 / count);
                if weights.iter().all(|weight| weight.unsigned_abs() <= limit.unsigned_abs()) {
                    Ok(())
                } else {
                    Err(GraphError::Overflow(format!(
                        "Blossom V with {} needs weights between -{limit} and {limit} here",
                        stringify!($t)
                    )))
                }
            }

            fn to_f64(self) -> f64 {
                self as f64
            }
        }
    )*};
}

integer_number!(i64, i128);

/// A heap key ordered by [`BlossomNumber::total_cmp`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Key<N>(pub(crate) N);

impl<N: BlossomNumber> PartialEq for Key<N> {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == Ordering::Equal
    }
}

impl<N: BlossomNumber> Eq for Key<N> {}

impl<N: BlossomNumber> PartialOrd for Key<N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<N: BlossomNumber> Ord for Key<N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check<N: BlossomNumber>() {
        // Otherwise the algorithm does not notice that an instance has no perfect matching.
        assert!(N::infinity().half() > N::no_matching_threshold());
        assert!(N::infinity() - N::no_matching_threshold() > N::no_matching_threshold());
    }

    #[test]
    fn half_of_infinity_is_above_the_threshold() {
        check::<f64>();
        check::<i64>();
        check::<i128>();
    }
}
