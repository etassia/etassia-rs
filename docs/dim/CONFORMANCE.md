# DIM conformance and emitters

Every JSON document under `dim/examples/` is validated in CI against
`dim/dim-0.2.schema.json` (the current wire contract). Examples stamped
`"dim": "0.1"` are also validated against the frozen
`dim/dim-0.1.schema.json`, so DIM 0.1 documents remain valid and render
byte-identically. The examples demonstrate the expected emitter shapes
for the major model families:

| Example | DIM | Notation | Model family |
|---|---|---|---|
| `flowchart-as-dim.json` | 0.1 | `generic` | generic graph / flowchart |
| `json-schema-as-dim.json` | 0.1 | `json-schema` | JSON Schema definitions/objects |
| `uml-class-as-dim.json` | 0.1 | `uml-class` | UML class / generalization view |
| `c4-container-as-dim.json` | 0.1 | `c4` | C4 container/component view |
| `express-as-dim.json` | 0.2 | `express-g` | EXPRESS-G entity level (ISO 10303-11 Annex D): entities, simple/defined types, enumeration, select, schema symbol, subtype constraint, inter-schema and page references |
| `ports-layout-as-dim.json` | 0.2 | `generic` | ELK ports, nested children, per-node/per-edge `layoutOptions`, node and edge formations |

## Emitter rules

1. New emitters emit `dim: "0.2"` and a lowercase `notation` family id;
   `dim: "0.1"` remains accepted unchanged. Use a DIM 0.2 member only in a
   document stamped `"dim": "0.2"` — field validation is closed per
   version.
2. Keep semantic content in node `content` blocks (`title`, `member`,
   `stereotype`, `note`); do not emit positions — layout is computed.
3. Express edge intent and formation with the `style` enum (0.1) or the
   DIM 0.2 `line` and `ends` formations (`solid`/`dashed`/`thick`;
   `open-circle`/`open-arrow`). When `ends` is present it supersedes the
   `style`-derived markers; do not emit UML marker vocabulary
   (generalization triangle, filled arrows, diamonds) for EXPRESS-G.
4. Express node formations with `shape`, `stroke`, `bars`, `frame`,
   `divider` (for example the EXPRESS-G symbol map in `dim/SPEC.md`
   §3.4); do not encode model types in the DIM.
5. Label edge ends with `labels[]` (`text`, `placement`, `side`,
   `role`, optional `offset`/`width`/`height`), one label per semantic
   piece (role, cardinality, inverse, branch marker). `label` remains for
   DIM 0.1 documents.
6. Use `link: {href}` on nodes (and optionally edges) for hotspots and
   anchors; numeric hrefs on iso-10303 `[.svgmap]` pages. Carry document
   `title` and `description` for `<title>`/`<desc>` accessibility
   metadata and EXPRESS-G page titles. Callbacks are never executed.
7. Keep figure accessibility/intent metadata beside the DIM content blocks
   so publishing pipelines can map it into semantic document XML.
8. Use `layoutOptions` (graph, node or edge) only for documented ELK
   options with string values; unknown keys are rejected by the engine
   rather than silently ignored.
9. Emit no pixel styling: colours, fonts, and stroke widths stay in the
   renderer theme. Rendered SVG must pass the SVG Tiny 1.2 / RFC 7996
   profile (endpoint glyphs as primitives, generic font families, no
   `overflow`).

## Conformance tests

- Schema: JSON Schema draft-07 validation over every example —
  `dim-0.2.schema.json` for all examples, `dim-0.1.schema.json` for the
  `dim: "0.1"` examples (docs CI).
- Engine: `crates/etassia-dim/tests/` in etassia-rs renders representative
  DIM 0.1 and DIM 0.2 documents, checks determinism and the SVG Tiny 1.2
  profile, and rejects unsupported versions and unknown fields.
- Ruby model: `spec/etassia/dim_document_spec.rb` in etassia parses,
  validates and round-trips DIM 0.1 and DIM 0.2 documents, rejecting
  unknown fields and 0.2 members under a 0.1 stamp.
- Emitter round-trip: each model tool's fixture should validate against
  the schema before being handed to the native DIM renderer.
