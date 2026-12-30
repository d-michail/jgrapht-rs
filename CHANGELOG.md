# Changelog

All notable changes to jgrapht-rs are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crates follow
[Semantic Versioning](https://semver.org/). Both crates, `jgrapht` and `jgrapht-io`, share one
version.

## [1.4.0] - 2026-12-30

### Added

- `alg::cycle::shortest_directed_cycle_through`: a minimum-weight directed cycle through a given
  vertex, from jgrapht/jgrapht#1446.

### Fixed

- The rustdoc of `ClusteringCoefficient` gave a wrong running time (jgrapht/jgrapht#1439).

## [1.3.2] - 2026-12-27

### Added

- Blossom V runs with weights of any size: `BlossomNumber` is implemented for `dashu_int::IBig`,
  for perfect and other matchings, with exact dual solutions.

### Changed

- `BlossomNumber` requires `Clone` instead of `Copy`, and its methods `infinity` and
  `no_matching_threshold` are replaced by `limits`, which depends on the weights. This only affects
  code that is generic over `BlossomNumber`; add a `Copy` bound there if you need it.

## [1.3.1] - 2026-12-27

### Added

- `KolmogorovWeightedMatching::dual_solution` returns a `WeightedMatchingDualSolution`: values for
  the vertices and for blossoms that prove that a matching of maximum or minimum weight, not only a
  perfect one, is optimal. With integer weights the proof is exact.

## [1.3.0] - 2026-12-26

Exact Blossom V matchings with integer weights, and more cases in which `jgrapht-io` lost data
without an error or wrote files that cannot be read.

### Added

- `KolmogorovWeightedPerfectMatching`, `KolmogorovWeightedMatching` and `BlossomVDualSolution` have
  a type parameter for the number type, `f64` by default. With `i64` or `i128` the computation is
  exact: `with_weights` takes the weights, `exact_weight` returns the weight of the matching. The
  new sealed trait `BlossomNumber` describes the number types.

### Fixed

- `KolmogorovWeightedPerfectMatching::dual_solution` could contain a blossom that had been expanded
  during the run, with a dual of the wrong sign. The matchings were not affected.
- GEXF export writes the attribute `label` of a vertex as its label. It wrote the identifier and
  dropped the attribute. Vertices without the attribute are still labelled with the identifier.
- DOT export quotes attribute names, and values of type `AttributeType::Identifier`, that are not DOT
  identifiers or are keywords, such as `x y` and `node`.
- DOT export writes the cluster attributes of a subgraph as `graph [ ... ]`. The former
  `name [ ... ]` was a vertex called like the subgraph.
- DOT export of a graph that allows parallel edges writes each edge once, in the first subgraph that
  has it. Repeated edges were read as additional edges.
- DOT import merges the attributes of a repeated edge in a `strict` graph; it dropped all but the
  first ones.
- GEXF import applies the `<default>` of an attribute, and GraphML import that of a graph attribute.
  The exporters leave out values that equal the default, so these were lost.
- GraphML import reads an empty `<data/>` as an empty value; it was ignored.
- sparse6 export of some graphs with 2, 4, 8 or 16 vertices was read with an additional loop.
- graph6 and digraph6 import checks the length of the data before it creates the vertices.
- LEMON export quotes identifiers with whitespace and those that start with `"`, `#` or `@`; Visio
  export quotes those with commas, quotes or line breaks.
- JSON export writes the boolean value `1` as `true`; it wrote `false`.
- GML export of an unweighted graph keeps an edge attribute `weight` when `ExportEdgeWeights` is set.
- GraphML export declares attributes whose type GraphML does not have, such as HTML, as `string`.

### Changed

- Exports that would lose data or write an invalid file are now an `IoError::Export`:
  - two vertices with the same identifier, in any format that writes identifiers
  - parallel edges in digraph6 and CSV matrices
  - control characters that XML cannot contain, in GraphML and GEXF
  - matrix identifiers with whitespace, and DIMACS identifiers that are not integers
  - DOT HTML values with unbalanced angle brackets
  - boolean JSON attributes that are not boolean, and JSON collections that share a name with each
    other, `creator` or `version`
- DIMACS import rejects an edge weight that is not a number, which it ignored, and a vertex 0 when
  `renumber_vertices(false)` maps the numbers to zero-based ones, where it became vertex 1.
- DOT import reports HTML values with `AttributeType::Html` instead of `String`.
- `dot::is_valid_id` requires balanced angle brackets: `<b>x</b>` is three identifiers, `<<b>x</b>>`
  is one.

## [1.2.1] - 2026-12-23

### Fixed

- GraphML export silently dropped attributes when the graph, the vertices and the edges had one with
  the same name: `GraphMlExporter::register_attribute` kept only the last registration of a name, as
  JGraphT does. It now keeps one for each of them. `unregister_attribute` removes all of them.

## [1.2.0] - 2026-12-23

Importers and exporters of `jgrapht-io`: files that survive a round trip, one callback API for all
formats with attributes, and errors that say where they are.

### Added

- `GmlImporter`, `DotImporter`, `JsonImporter`, `GraphMlImporter` and `GexfImporter` now have the
  same callbacks: `set_vertex_with_attributes_factory`, `set_edge_with_attributes_factory` and the
  graph, vertex and edge attribute consumers. The new `try_set_vertex_with_attributes_factory` and
  `try_set_edge_with_attributes_factory` take factories that can fail, which stops the import with
  `IoError::Callback`.
- `GmlExporter::with_vertex_id_provider`. Identifiers that are not integers, and duplicates, are an
  `IoError::Export`.
- `GmlImporter::set_string_syntax` with `GmlStringSyntax::Entities`, for files that follow the GML
  specification (`&quot;`, `&amp;`, `&#233;`, `&eacute;`, literal backslashes). The default stays
  JGraphT's dialect, where entities are plain text.
- `dot::read_header` reads the direction, strictness and name of a DOT document, to choose the
  graph type before the import. `dot::quote_id` writes any text as a DOT identifier.
- `MAX_NESTING_DEPTH` (128), the nesting that the GML, JSON and DOT importers accept.

### Changed

- **GML export** always escapes `"` and `\` in strings, as `\"` and `\\`; before, it did so only with
  `EscapeStringsAsJava`, as JGraphT does. Output without these characters is unchanged.
- **DOT export** doubles the backslashes directly before a `"` or at the end of a value. Other
  backslashes, such as `\n` and `\l`, are written as before. Graph attribute values that are not DOT
  identifiers are now quoted. `is_valid_id` (and so the exporter) rejects quoted identifiers with an
  unescaped quote inside or an escaped one at the end.
- **GML import** decodes all Java string escapes, as JGraphT does, and no longer only `\"`. A file
  with literal backslashes, including one that 1.1.0 wrote without `EscapeStringsAsJava`, now reads
  `\n` as a newline; `GmlStringSyntax::Entities` keeps backslashes.
- **DOT import** halves the backslashes directly before a `"`: `"end\\"` is the value `end\`. The
  value `a\"b`, which 1.1.0 and JGraphT write as `"a\\"b"`, is an error in that form, as in
  Graphviz.
- **GML export** fails with `IoError::Export` instead of writing what no GML reader accepts: edge
  identifiers that are not integers, infinite or NaN numbers, and attribute names that are not GML
  keys.
- Syntax errors of the GML, JSON and DOT importers start with `FORMAT line L, column C:`. They are
  still `IoError::Import`.
- GML, JSON and DOT input nested deeper than `MAX_NESTING_DEPTH` is an error.
- The GEXF importers report the `label` and `type` of edges and the `pid` of nodes, and
  `GmlImporter` reports the `ID` of vertices that only edges mention, as JGraphT does.
- GraphML string values keep leading and trailing whitespace, as in JGraphT.

### Fixed

- GML import read non-ASCII text as Latin-1 (`é` became `Ã©`).
- Deeply nested GML, JSON and DOT input overflowed the stack and aborted the process.
- GML import rejected numbers with an exponent or a plus sign.
- GraphML import dropped `&amp;`, `&lt;`, character references and CDATA sections from values.
- GraphML and GEXF export wrote carriage returns, and GEXF newlines and tabs, in a form that XML
  readers turn into other whitespace.
- GraphML and GEXF import accepted documents that end inside an element.
- DOT import panicked when an assignment had the name of a vertex with edges
  (`graph { a -- b; a = c }`), and read quoted identifiers such as `"node"` as keywords.
- DOT export wrote graph, vertex and subgraph identifiers and graph attribute values that are
  keywords (`node`, `edge`, `graph`, `digraph`, `subgraph`, `strict`) without quotes, which is a
  syntax error in Graphviz or changes the meaning of the file. They are now quoted.
- GML import panicked in debug builds when a node had the largest `i64` as its identifier and
  another had none.
- JSON import took quadratic time in the length of the document.
- The order of defaulted GraphML attributes was random.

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
