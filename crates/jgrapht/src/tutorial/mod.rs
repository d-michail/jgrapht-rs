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

//! Step-by-step tutorials.
//!
//! The [`guide`](crate::guide) is a tour of everything the crate offers and the
//! [`cookbook`](crate::cookbook) answers "how do I compute X?". The tutorials teach by building:
//! each chapter starts from nothing, adds one idea at a time and ends with a working program.
//! Every code block is a doctest, so it compiles and runs with the crate.
//!
//! | Chapter | You will learn |
//! |---|---|
//! | [`getting_started`] | build a graph, query it, find shortest paths and a spanning tree |
//! | [`custom_types`] | use your own vertex and edge types, attach data, change how weights are read |
//! | [`sparse_graphs`] | store a large graph compactly and run the same algorithms on it |
//! | [`algorithms`] | the conventions every algorithm follows: results, absent values, errors, capabilities |
//!
//! Two more places to go afterwards: the module documentation of [`alg`](crate::alg), whose pages
//! say which algorithm to pick for a problem, and `jgrapht-io` for reading and writing files.

pub mod algorithms;
pub mod custom_types;
pub mod getting_started;
pub mod sparse_graphs;
