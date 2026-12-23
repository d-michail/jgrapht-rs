# Changelog

All notable changes to jgrapht-rs are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crates follow
[Semantic Versioning](https://semver.org/). Both crates, `jgrapht` and `jgrapht-io`, share one
version.

## [1.1.0] - 2026-12-23

Louvain and Leiden community detection.

### Added

- `alg::clustering::LouvainClustering` and `LeidenClustering`: multilevel community detection by
  modularity (both) or the Constant Potts Model (`Quality::Cpm`, Leiden), with a resolution
  parameter and any `RngCore`. Ported from jgrapht/jgrapht#1437, which is still open upstream.
  Constructors reject a non-positive or infinite resolution (`InvalidParameter`) and
  `clustering()` rejects negative, NaN and infinite edge weights (`InvalidWeight`). Nothing is
  cached: every call runs the algorithm again. Leiden stops iterating once an iteration improves
  the quality by less than a relative tolerance (default `1e-3`, `with_tolerance`), where the
  upstream code runs until the quality stops changing and can use all 100 iterations (30 times
  slower than Louvain on a random graph); `with_tolerance(0.0)` restores that, and
  `with_max_iterations` caps the iterations.

## [1.0.2] - 2026-12-12

Bug fixes ported from upstream JGraphT, overlapping clustering, and results that no longer depend
on Java hash codes.

### Added

- `alg::clustering::OverlappingClustering`: overlapping community detection by friendship group
  inference (Rees and Gallagher), from jgrapht/jgrapht#1394. Clusters may share vertices;
  isolated vertices are not clustered. `friendship_groups` and `maximal_friendship_groups` expose
  the intermediate results.
- `generate::EgonetGraphGenerator`: the egonet of a vertex within a radius, with or without the
  ego, with new edges or the source graph's edges.
- `BfsShortestPath::single_source_within`: breadth-first shortest paths limited to a radius.

### Changed

- `GreedyModularityAlgorithm`, `LabelPropagationClustering` and `WeakChordalityInspector` no
  longer reproduce the iteration order of Java's `HashSet`/`HashMap`; results never depend on
  Java hash codes. Greedy modularity finds the same clusters on the upstream test graphs (listed
  in another order); label propagation picks different, equally random, labels for a given seed.
- `CsvImporter` rejects empty input in every format; before, only the matrix format did
  (jgrapht/jgrapht#1401).
- `GexfExporter` writes GEXF 1.3 (jgrapht/jgrapht#1428).
- The rustdoc of `ClusteringAlgorithm` and `Clustering` no longer promises a partition, and the
  guide, cookbook and algorithm selection tables cover the additions.

### Deprecated

- `GreedyModularityAlgorithm::with_java_hash` has no effect; remove the call.

### Fixed

- `HowardMinimumMeanCycle` could loop forever or return a walk that did not match its weight:
  the cycle is now extracted as soon as it is found (jgrapht/jgrapht#1397).
- `EppsteinShortestPathIterator` and `EppsteinKShortestPath` could miss paths: the rest heap is
  attached to the outroot (jgrapht/jgrapht#1399).
- `CapacitatedSpanningTree::is_capacitated_spanning_tree` truncated fractional demands
  (jgrapht/jgrapht#1403).
- `HopcroftKarp` and `SparseEdmonds` maximum cardinality matchings report the sum of the edge
  weights as the matching weight instead of the cardinality (jgrapht/jgrapht#1404).
- `BiconnectivityInspector::is_biconnected` reported a disconnected graph with a single block as
  biconnected (jgrapht/jgrapht#1409).
- `BoundedPrunedYenKShortestPath` merged paths through different parallel edges: paths and root
  prefixes are compared by their edges (jgrapht/jgrapht#1419, jgrapht/jgrapht#1430).
- `LeichtHolmeNewmanIndexLinkPrediction` multiplied by the second degree instead of dividing by
  the product of the degrees (jgrapht/jgrapht#1429).

## [1.0.1] - 2026-11-01

Documentation-only release: tutorial, cookbook and algorithm selection tables.

## [1.0.0] - 2026-10-28

First release of the port.

[1.0.2]: https://github.com/d-michail/jgrapht-rs/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/d-michail/jgrapht-rs/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/d-michail/jgrapht-rs/releases/tag/v1.0.0
