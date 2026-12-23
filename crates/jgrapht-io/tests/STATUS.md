# `jgrapht-io` port status

The sibling Java `jgrapht-io` checkout is the behavioral oracle. A format is **done** only after all
applicable upstream tests have been ported; **partial** means the public implementation exists but
the complete Java test matrix has not yet been brought across.

| Area | State | Current coverage |
|---|---|---|
| shared layer | done | all 13 upstream classes audited; attributes and types, structured errors, string/stream importer and exporter traits, event contracts, complete exporter-provider management and stable/configurable integer IDs covered |
| DIMACS | done | all 23 applicable `IntegerIdProvider`, event-driven importer, graph importer and exporter tests ported with the upstream Mycielski fixtures |
| CSV / DSV | done | all 37 applicable DSV, importer and exporter tests ported; single records, a missing final line ending and empty input (an error, as upstream), Visio export, multiline quoting, custom delimiters and every matrix parameter combination covered |
| graph6 / sparse6 / digraph6 | done | all 30 upstream importer/exporter cases ported, including canonical encodings, large named graphs, pseudographs, factories and randomized round trips |
| JSON | done | all 23 upstream importer/exporter cases ported, including mixed IDs, typed and nested attributes, factories, escapes, null edge collections and custom collection names |
| GML | done | all 33 upstream importer/exporter cases ported, including attributes and nested lists, singletons, implicit vertices, graphics sections, parameters and reserved-key validation; `gml.rs` adds string escapes, entities, signed and exponent numbers and vertex-id providers |
| Lemon | done | all 5 upstream exporter cases ported, including default and weighted output, Java string escaping and parameter toggles |
| Matrix | done | all 3 upstream exporter cases ported, covering directed and undirected adjacency, Laplacian and normalized Laplacian output |
| DOT | done | all 52 upstream importer/exporter/utility cases ported, including scoped defaults, nested endpoint subgraphs, ports, strict graphs, HTML values, factories, consumers and subgraph export; `dot.rs` adds backslash round trips, `read_header` and `quote_id` |
| GraphML | done | all 49 upstream exporter, graph importer, simple importer, event importer and integer edge-list cases ported, including typed defaults, nested graphs, validation, factories, consumers and registered attributes |
| GEXF | done | all 11 upstream exporter, simple importer and event importer cases ported, including typed declarations, metadata, nested-graph exclusion, consumers, options, labels, edge types and weights |
| TSPLIB | done | all 24 upstream importer cases ported, including rich metadata, nine distance types, complete weighted graphs, distinctness checks, embedded and standalone tours, and validation failures |

## Tests beyond the Java suite

| File | Coverage |
|---|---|
| `attribute_round_trip.rs` | GML, DOT, JSON, GraphML and GEXF keep random identifiers and values with special characters; truncated documents are errors; randomly damaged ones never panic |
| `lossless.rs` | what is exported can be read back or is an export error, for all formats; defaults, subgraphs, identifiers, all small sparse6 graphs |
| `attribute_callbacks.rs` | the same factories, fallible factories and consumers on all five importers |
| `nesting.rs` | nesting up to `MAX_NESTING_DEPTH` is read on a 1 MB stack; deeper input is an error |
| `error_positions.rs` | line and column of GML, JSON and DOT syntax errors |
| `malformed_input.rs`, `boundary_failures.rs`, `io_failures.rs` | corrupted input, broken graphs, failing callbacks and streams |

## Deliberate deviations from Java

The GML and DOT string handling, the GML numbers and the GML nesting were compared by running the
Java classes on the same input; the rest by reading the Java sources.

- GML export escapes `"` and `\` even without `EscapeStringsAsJava`; Java writes them raw and cannot
  read the result. With the option, Java also writes non-ASCII characters as `\uXXXX`; the port
  writes UTF-8. Java's own GML lexer cannot read a string that ends in an escaped backslash.
- GML import keeps a backslash that starts no Java escape; Java drops it, or fails for a malformed
  `\u`. It accepts `+2` and `1.5E3`, which the GML specification allows and Java rejects, and
  64-bit identifiers. Entities are plain text as in Java, unless `GmlStringSyntax::Entities` is set.
- GML export rejects identifiers, keys and numbers that are not valid GML; Java writes them.
- DOT export doubles backslashes before a quote and at the end of a value, and import halves them;
  Java writes `"end\"`, which it cannot read. Graph attribute values are quoted when needed,
  and so are identifiers that are keywords, which Java writes unquoted and cannot read.
- GML, JSON and DOT input nested deeper than `MAX_NESTING_DEPTH` is an error; Java throws a
  `StackOverflowError` at a depth that depends on the stack.
- `GraphMlExporter` keeps attributes of the graph, the vertices and the edges that share a name; Java
  keeps only the last one registered and drops the values of the others.
- GEXF export writes the vertex attribute `label` as the label; Java writes the identifier and drops the
  attribute. GEXF import applies attribute defaults, and GraphML import those of the graph.
- DOT export quotes attribute names, writes cluster attributes as `graph [ ... ]` and, in graphs with
  parallel edges, writes an edge of a subgraph only there; Java writes a vertex named after the
  subgraph and the edge twice.
- Duplicate vertex identifiers, parallel edges in digraph6 and CSV matrices, characters that XML cannot
  contain, and identifiers that the matrix and DIMACS formats cannot hold are export errors; Java
  writes the file. LEMON and Visio identifiers are quoted when needed.
- sparse6 export pads with a zero first where the format requires it; Java always pads with ones, which
  adds a loop to some graphs with 2, 4, 8 or 16 vertices.
- DIMACS import rejects weights that are not numbers; Java ignores them.
- The attribute-aware factories of the GML, GraphML and GEXF importers, the graph attribute
  consumers of GML and JSON, `read_header` and `quote_id` have no Java counterpart.

Current Rust integration tests: 410, including injected reader/writer failures, importer reuse and
direct shared-layer parity coverage. All planned formats and the shared layer are complete.
