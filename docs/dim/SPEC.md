# The Diagram Interchange Model (DIM) — draft 0.2

Status: draft for review. This document defines the interchange that lets
model-holding tools draw through Etassia without Etassia parsing their
models. It is the boundary between the frontends and the engine.

DIM 0.2 is additive over DIM 0.1: a document stamped `"dim": "0.1"` remains
valid and renders byte-identically, and a document stamped `"dim": "0.2"`
may use the formation vocabulary in sections 3.4–3.7. The vocabulary names
drawn formations, not model types, and keeps colours, fonts and stroke
widths in the renderer theme.

## 1. Purpose

Etassia reads diagram sources through its notation registry: the Mermaid
and PlantUML families claim and parse their own text. Diagrams, however,
are also derived from models — XML Schema, JSON Schema, UML, EXPRESS — and
the authoritative parsers of those models live in the LutaML stack
(lutaml-xsd, lutaml-jsonschema, ea, expressir), not inside the engine.

The Diagram Interchange Model (DIM) is the contract between those two
worlds. A model tool walks its own object model, emits a DIM document, and
hands it to the engine over the same C ABI the text notations use. The
engine never parses a schema; the model tool never lays out or renders.
Each side changes on its own schedule, held together by the version stamps
in every DIM document.

DIM is deliberately a superset of the ELK JSON graph that elkjs and elkrb
speak: positions and geometry come from the ELK vocabulary, and the DIM
extensions add what rendering needs beyond layout — content, style
intent, and provenance. A graph that elkrb lays out today is already a
valid DIM document.

## 2. Document shape

A DIM document is a JSON object with these members:

- `dim` — the literal string `"0.1"` or `"0.2"`, the version of this
  specification the document was written against;
- `notation` — the identifier of the family the view expresses, for
  example `"uml-class"` or `"express-g"`, carried for provenance and for
  renderer hints; the identifier set is open;
- `title` — optional DIM 0.2 document title, rendered as the `<title>`
  child of the output `<svg>`;
- `description` — optional DIM 0.2 document description, rendered as the
  `<desc>` child of the output `<svg>`;
- `graph` — an ELK JSON graph object (`id`, `children`, `edges`,
  `layoutOptions`), extended by the members defined in section 3.

The engine entry is the registry notation `dim`: a source whose detected
notation is `dim` is parsed as a DIM document. Text notations keep their
own entries; DIM is their peer, not their replacement.

### 2.1 Versioning and compatibility

- **0.1 is accepted unchanged.** A DIM 0.1 document parses, validates
  against `dim/dim-0.1.schema.json` and renders byte-identically to before.
  The 0.1 schema file is frozen as published; it omits the node `ports`
  and per-node/per-edge `layoutOptions` members that section 3.1 and 3.2
  already document, so the 0.2 schema carries those members for both
  versions (the 0.1 drift fix).
- **0.2 is opt-in via `dim`.** The DIM 0.2 members of sections 3.4–3.7
  are used only in a document stamped `"dim": "0.2"`. A 0.1 document that
  carries a 0.2-only member is invalid.
- **Unknown versions are rejected.** An engine that receives a `dim`
  value other than `"0.1"` or `"0.2"` rejects the document before any
  other validation, with the engine's unsupported-version error.
- **Schema files.** `dim/dim-0.1.schema.json` validates 0.1 documents.
  `dim/dim-0.2.schema.json` is the current wire contract and validates
  both: a 0.1-tagged document is checked against the 0.1 vocabulary, and
  a 0.2-tagged document against the 0.2 vocabulary. Both schemas are
  JSON Schema draft-07 with closed objects (`additionalProperties:
  false`).
- **Version triple.** The document member of the version triple is the DIM
  version the engine speaks, `0.2`; DIM 0.1 documents remain accepted and
  render byte-identically through the 0.1 renderer. See section 4 and
  `VERSION_TRIPLE.md`.

## 3. Extensions over ELK JSON

### 3.1 Node extension

An ELK node gains one optional member:

- `content` — an array of blocks, drawn top to bottom inside the node
  rectangle. A block is `{"kind": "label", "text": "...", "role":
  "title"|"member"|"stereotype"|"note"}` in this draft; further kinds
  (compartments, headers) are expected and are added by version bumps,
  never by side channels.

Standard ELK JSON node members pass through to the layout engine too:
`children` nests a compound node's children (laid out per level,
coordinates relative to the parent, the parent sized from its children
plus padding), and `ports` declares fixed connection points on the node's
boundary (`id` required, `x`/`y` default 0, optional `width`/`height`,
`side` one of `NORTH`, `SOUTH`, `EAST`, `WEST`, `UNDEFINED` with default
`UNDEFINED`, and `index` default -1). An edge endpoint may name a port id
instead of a node id. Per-node ELK `layoutOptions` are accepted with the
same string-to-string shape as the graph's.

### 3.2 Edge extension

An ELK edge gains two optional DIM 0.1 members:

- `label` — `{"text": "..."}`; the layout engine's label pass places the
  label box at the arc-length midpoint of the edge route, stacked above
  the line;
- `style` — `"association" | "generalization" | "composition" |
  "dependency" | "reference"`, the semantic intent of the line. The
  renderer maps the intent to its marker and stroke vocabulary; the DIM
  does not carry pixel styling.

Standard ELK `layoutOptions` on an edge are honoured, for example
`{"edge.routing": "orthogonal"}`; a routed edge with bend points is drawn
as a path through them. `sections` is layout output and is ignored on
input. DIM 0.2 adds the formation members of sections 3.5 and 3.6.

### 3.3 Layout options

Layout options are the ELK option strings on the graph's
`layoutOptions`, including `elk.algorithm` (whose value selects the
engine's layout crate, `layered` today) and `elk.direction`. Edge
endpoints, ports, nested children and per-edge routing options are laid
out by `elkr`, whose version and algorithm are part of the version triple
below. A DIM author may pin layout behavior, but positions themselves are
computed, not carried: a DIM document describes what to draw, never where
it lands. A node or edge may also carry `layoutOptions` of the same
string-to-string shape.

### 3.4 Node formations (DIM 0.2)

A DIM 0.2 node gains these optional members. Each names a drawn
formation; the renderer maps it to its theme, and the tables below name
the EXPRESS-G construct (ISO 10303-11 Annex D) each formation draws.

| Field | Values | Drawn formation |
|---|---|---|
| `shape` | `"rect"` (default) \| `"rounded"` \| `"ellipse"` | Outline family: rectangle, rounded (a pill/stadium with fully rounded ends, as an EXPRESS-G page or inter-schema reference symbol), or ellipse inscribed in the node box. |
| `stroke` | `"solid"` (default) \| `"dashed"` | Outline style. |
| `bars` | `"none"` (default) \| `"left"` \| `"right"` | Double vertical rule at the left or right edge of the shape: the shape outline plus one inner vertical rule inset one tenth of the width (the ISO 10303-11 Annex D simple/SELECT/ENUMERATION symbol). |
| `frame` | `"none"` (default) \| `"solid"` \| `"dashed"` | Enclosing rectangular frame around the shape. |
| `divider` | boolean (default `false`) | Horizontal header rule inside the shape; the first content line sits in the upper band, following content lines in the lower band. |
| `link` | `{ "href": "...", "title"?: "...", "target"?: "..." }` | Wraps the node's ink in an `<a href="...">` (section 3.7). |

Text placement: by default every `content` line is centred and stacked
top to bottom. With `divider: true` the first content line sits in the
upper band above the rule and any following lines in the lower band. With
`frame` other than `"none"` the shape sits inside the frame: content
renders inside the shape, and additional content lines beyond the first
(for example an inter-schema rename) render below the rounded shape,
inside the frame.

| EXPRESS-G symbol | DIM 0.2 node formation |
|---|---|
| entity | `shape: "rect"`, `stroke: "solid"`, `bars: "none"`, name in the title block |
| simple data type, `GENERIC`, `GENERIC_ENTITY` | `shape: "rect"`, `bars: "right"` |
| `ENUMERATION` | `shape: "rect"`, `stroke: "dashed"`, `bars: "right"` (no literal list is drawn) |
| `SELECT` | `shape: "rect"`, `stroke: "dashed"`, `bars: "left"` |
| defined type | `shape: "rect"`, `stroke: "dashed"` |
| schema | `shape: "rect"`, `divider: true` (name in the upper band, lower band empty) |
| subtype constraint | `shape: "ellipse"` (`(ABS)` and `*` stay text in the title block) |
| page reference | `shape: "rounded"`, content `page#, ref#` |
| inter-schema reference (USE) | `shape: "rounded"`, `frame: "solid"`, qualified `schema.definition` as the first content line, rename as a following line |
| inter-schema reference (REFERENCE) | `shape: "rounded"`, `frame: "dashed"`, same content |
| extensible `(EX)`, generic entity `*`, `(ABS)`, `(AE)` | text prefixes/suffixes in the node's content blocks |

### 3.5 Edge formations (DIM 0.2)

A DIM 0.2 edge gains these optional members:

| Field | Values | Drawn formation |
|---|---|---|
| `line` | `"solid"` (default) \| `"dashed"` \| `"thick"` | Line weight and dash intent; the theme maps it to pixels (normal solid, dashed, heavier solid). Without `line`, the 0.1 default normal solid line is drawn. |
| `ends` | `{ "source"?: glyph, "target"?: glyph }`; glyph is `"none"` \| `"open-circle"` \| `"open-arrow"` | Endpoint glyphs drawn as SVG primitives at the route ends, oriented along the first/last route segment. An omitted key means `"none"`. |
| `link` | `{ "href": "...", "title"?: "...", "target"?: "..." }` | Wraps the edge's ink (route, endpoint glyphs, labels) in an `<a href="...">` (section 3.7). |

`ends` supersedes the `style`-derived markers: when `ends` is present the
renderer draws the named primitive glyphs (`circle` for `open-circle`,
`polyline`/`path` for `open-arrow`) instead of the 0.1 marker for
`style`. When `ends` is absent the 0.1 `style` marker mapping applies:
`association` and `reference` draw a filled arrow at the target,
`generalization` an open triangle, `composition` a diamond, and
`dependency` an open arrow. `style` remains accepted for notation-neutral
intent and 0.1 compatibility; an EXPRESS-G emitter does not emit UML
marker styles.

| EXPRESS-G relationship | DIM 0.2 edge formation |
|---|---|
| explicit attribute | `line: "solid"`, `ends.target: "open-circle"` |
| optional attribute | `line: "dashed"`, `ends.target: "open-circle"` |
| derived attribute | `line: "solid"`, `ends.target: "open-circle"`, role label prefixed `(DER)` |
| inverse attribute | the explicit attribute's line; the inverse name sits on the opposite label side (section 3.6) |
| defined type representation | `line: "solid"`, `ends.target: "open-circle"` |
| `SELECT` membership | `line: "solid"`, `ends.target: "open-circle"` |
| subtype/supertype | `line: "thick"`, `ends.target: "open-circle"` (the circle at the subtype end) |
| extension of an extensible constructed type | `line: "thick"`, `ends.target: "open-circle"` |
| subtype constraint to supertype | `line: "dashed"`, `ends.target: "open-arrow"` |
| subtype constraint to subtype | `line: "solid"`, `ends.target: "open-arrow"` |
| `TOTAL_OVER` coverage | `line: "solid"`, `ends.target: "open-arrow"` |
| schema USE interface | `line: "solid"`, `ends.target: "open-circle"` |
| schema REFERENCE interface | `line: "dashed"`, `ends.target: "open-circle"` |

### 3.6 Edge labels (DIM 0.2)

A DIM 0.2 edge may carry `labels`, an array of positioned label objects.
The 0.1 `label` member remains accepted; when both are present both are
drawn (`label` at the midpoint above the line, and every `labels` entry
as specified).

| Field | Values | Meaning |
|---|---|---|
| `text` | non-empty string (required) | The label text. |
| `placement` | `"source"` \| `"middle"` (default) \| `"target"`, or a number from 0.0 to 1.0 | Where along the route the label sits: the named anchor, or the fraction of arc length from the source endpoint (0.0 source, 1.0 target). |
| `side` | `"above"` (default) \| `"below"` \| `"left"` \| `"right"` | The side of the route anchor where the label box sits, in the page frame: `above`/`below` move it toward smaller/larger y, `left`/`right` toward smaller/larger x. Emitters use `above`/`below` for horizontal runs and `left`/`right` for vertical runs. |
| `offset` | number (default 0) | Renderer-unit clearance added to the label's default anchor: the renderer moves the label box `offset` units away from the route in the direction of `side`, and for `source`/`target` placement also keeps it `offset` units clear of the endpoint along the route. Labels sharing a placement and side are stacked outward from the route in array order. |
| `role` | string | Optional emitter-chosen semantic tag, not drawn (conventional values: `role`, `cardinality`, `inverse`, `branch`, `rename`). The set is open. |
| `width`, `height` | non-negative numbers | Optional emitter text-measurement size for the label box, under the same honest-size contract as node `width`/`height`. When omitted the renderer estimates from the text. |

| EXPRESS-G label | DIM 0.2 label formation |
|---|---|
| role name at the attribute end | `placement: "source"`, one side, `role: "role"` |
| cardinality (`S[1:1]`, `L[1:?]`, `A[1:3]`, `S[0:1]`, `*`, `[]`) at the attribute or representation end | `placement: "source"`, opposite side from the role name, `role: "cardinality"` |
| inverse name on the opposite side of the line | same `placement` as the role label, the opposite `side`, `role: "inverse"` |
| `(DER)`, `(INV)`, `(RT)`, `old > new` prefixes and annotations | label text, `role: "role"` (or `"inverse"` / `"rename"`) |
| `1` / `&` at an `ONEOF`/`AND` branch junction | `placement: "source"` or a 0.0–1.0 fraction at the junction, `role: "branch"` |
| definition name beside a schema interface line | label on the connector line, `role: "rename"` or `"name"` |
| `page#, ref#` | node content of the page reference node (section 3.4), not an edge label |

### 3.7 Links and document metadata (DIM 0.2)

`link` is an optional object on a node or an edge:

- `href` — required non-empty string; the renderer wraps the node's ink
  (shape and content) or the edge's ink (route, endpoint glyphs, labels)
  in an SVG `<a href="...">`. On iso-10303 `[.svgmap]` pages the href is
  the numeric hotspot ordinal matching the remark list; other pages may
  carry any href.
- `title` — optional advisory link title text.
- `target` — optional link target token (for example `_blank`) for
  output formats that support it.

A renderer emits `href` as a plain link attribute and never executes
callbacks, scripts, or event handlers carried by a document.

Document `title` and `description` strings render as the `<title>` and
`<desc>` children of the root `<svg>`, in that order, before the ink.
EXPRESS-G pages carry titles such as "Complete entity level diagram of
..." and "Complete schema level diagram of ...", with "Page X of N" in
the same metadata. Link and document metadata never affect layout.

### 3.8 Validation rules

The wire contract is closed: every object rejects members not listed for
its DIM version (`additionalProperties: false` in both schemas, and
deny-unknown-fields in the engine).

- **Document.** `dim`, `notation` and `graph` are required. `dim` is
  `"0.1"` or `"0.2"`; any other value is rejected with an
  unsupported-version error before field validation. `notation` matches
  `^[a-z][a-z0-9_-]*$`. `title` and `description` are strings, allowed
  only in 0.2.
- **Graph.** `id` is required; `layoutOptions` maps strings to strings;
  `children` and `edges` are arrays.
- **Node.** `id` is a required non-empty string (the SVG group id, so it
  must be XML-ID safe). `width` and `height` are numbers; `x` and `y` are
  layout output and ignored on input. `content` blocks require `kind`
  exactly `"label"` and a non-empty `text`, with `role` one of `title`,
  `member`, `stereotype`, `note` (default `member`). `children` is a
  recursive array of nodes. `ports` require `id`; `x`/`y` are numbers
  (default 0), `width`/`height` optional numbers, `side` one of `NORTH`,
  `SOUTH`, `EAST`, `WEST`, `UNDEFINED` (default `UNDEFINED`), `index` an
  integer (default -1). `shape`, `stroke`, `bars` and `frame` take the
  enum values of section 3.4; `divider` is a boolean; `link` requires a
  non-empty `href` string and takes optional string `title` and `target`.
- **Edge.** `id`, `sources` and `targets` are required; `sources` and
  `targets` are arrays of at least one endpoint string (a node id or a
  port id). `label` is `{ "text": string }`; `labels` entries require a
  non-empty `text`, `placement` is one of `source`/`middle`/`target` or a
  number in [0, 1], `side` is one of the section 3.6 enum, and `offset`,
  `width`, `height` are numbers with `width`/`height` non-negative.
  `style` takes the 0.1 enum; `line` and `ends` take the enums of section
  3.5. `link` has the node link shape. `sections` is layout output and
  ignored on input; `layoutOptions` maps strings to strings.
- **Version vocabulary.** A 0.1 document must not carry `title`,
  `description`, node `shape`/`stroke`/`bars`/`frame`/`divider`/`link`,
  edge `line`/`ends`/`labels`/`link`, or any other member introduced in
  0.2. The 0.2 schema enforces this by validating a 0.1-tagged document
  against the 0.1 vocabulary and a 0.2-tagged document against the full
  vocabulary.

## 4. Version stamping and the reproducibility contract

A rendered diagram is a function of three versions together:

1. the DIM document (its `dim` version and its content) — the triple's
   document member is the DIM version the engine speaks, `0.2`;
2. the layout engine and algorithm (the elkr crate version and the
   algorithm name);
3. the renderer (the etassia runtime version).

The engine reports this triple with its output, and the byte-identity
guarantee holds within one triple on one platform: the Ruby reference and
the Rust runtime render the same bytes for the same input on a given
operating system, while cross-OS identity is not yet claimed — host
`libm` `Math.*` results can move coordinates between macOS, Linux and
Windows, so the platform is part of the pinned environment. A change to
any member of the triple is a rendering change and is released as such.
DIM 0.2 is such a rendering change: the triple reports document `0.2`;
0.1 documents remain accepted and render byte-identically through the
0.1 renderer, while a 0.2 document uses the formation vocabulary of
sections 3.4–3.8. Consumers that require reproducible output pin the
triple and the platform; consumers that accept improvement update it
deliberately.

## 5. Examples

Both examples below are valid documents; the complete set, validated
against the schemas in CI, lives in `dim/examples/` (the conformance
table is `dim/CONFORMANCE.md`).

### 5.1 A UML class view (DIM 0.1)

```json
{
  "dim": "0.1",
  "notation": "uml-class",
  "graph": {
    "id": "root",
    "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "DOWN" },
    "children": [
      {
        "id": "c-address",
        "width": 180, "height": 90,
        "content": [
          { "kind": "label", "text": "Address", "role": "title" },
          { "kind": "label", "text": "+ street: String", "role": "member" },
          { "kind": "label", "text": "+ city: String", "role": "member" }
        ]
      },
      {
        "id": "c-person",
        "width": 180, "height": 110,
        "content": [
          { "kind": "label", "text": "Person", "role": "title" },
          { "kind": "label", "text": "+ name: String", "role": "member" },
          { "kind": "label", "text": "+ address: Address", "role": "member" }
        ]
      }
    ],
    "edges": [
      {
        "id": "e-person-address",
        "sources": ["c-person"], "targets": ["c-address"],
        "style": "association",
        "label": { "text": "lives at" }
      }
    ]
  }
}
```

### 5.2 An EXPRESS-G view (DIM 0.2)

A compact EXPRESS-G sketch showing the DIM 0.2 formation vocabulary
(entity, simple type with the right double rule, dashed defined type,
ellipse subtype constraint, thick subtype line with an open circle, and
role/cardinality labels). The full Annex D example, covering every node
and edge formation, sits in `dim/examples/express-as-dim.json`.

```json
{
  "dim": "0.2",
  "notation": "express-g",
  "title": "Complete entity level diagram of example (Page 1 of 1)",
  "description": "EXPRESS-G diagram of schema example",
  "graph": {
    "id": "schema-example",
    "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "DOWN" },
    "children": [
      { "id": "entity-person", "shape": "rect", "link": { "href": "1" },
        "content": [{ "kind": "label", "text": "person", "role": "title" }] },
      { "id": "entity-male", "shape": "rect", "link": { "href": "2" },
        "content": [{ "kind": "label", "text": "male", "role": "title" }] },
      { "id": "type-STRING", "shape": "rect", "bars": "right",
        "content": [{ "kind": "label", "text": "STRING", "role": "title" }] },
      { "id": "type-date", "shape": "rect", "stroke": "dashed",
        "content": [{ "kind": "label", "text": "date", "role": "title" }] },
      { "id": "sc-person", "shape": "ellipse",
        "content": [{ "kind": "label", "text": "*sc_person", "role": "title" }] }
    ],
    "edges": [
      { "id": "attr-first_name", "sources": ["entity-person"], "targets": ["type-STRING"],
        "line": "solid", "ends": { "target": "open-circle" },
        "labels": [{ "text": "first_name", "placement": "source", "side": "above" }] },
      { "id": "attr-nickname", "sources": ["entity-person"], "targets": ["type-STRING"],
        "line": "dashed", "ends": { "target": "open-circle" },
        "labels": [{ "text": "nickname", "placement": "source", "side": "above" }] },
      { "id": "subtype-male", "sources": ["entity-person"], "targets": ["entity-male"],
        "line": "thick", "ends": { "target": "open-circle" },
        "labels": [{ "text": "1", "placement": "source", "side": "above" }] },
      { "id": "sc-super", "sources": ["sc-person"], "targets": ["entity-person"],
        "line": "dashed", "ends": { "target": "open-arrow" } }
    ]
  }
}
```

### 5.3 Relation to ELK JSON

An ELK JSON document that elkrb consumes is a DIM document with the
`content`, `label`, `style` and DIM 0.2 formation members absent and the
`notation` set to `"generic"`. The mapping table:

| ELK JSON | DIM | Meaning |
|---|---|---|
| `id`, `children`, `edges`, `layoutOptions` | identical | the layout surface (per-node/per-edge `layoutOptions` included) |
| `ports` | identical | fixed connection points on a node's boundary |
| `x`, `y` on nodes, `sections` on edges | carried, ignored on input | layout output only |
| — | `dim` | specification version |
| — | `notation` | the expressing family |
| — | `title`, `description` (0.2) | document `<title>`/`<desc>` metadata |
| — | `content[]` | what to draw inside a node |
| — | node `shape`, `stroke`, `bars`, `frame`, `divider` (0.2) | the drawn node formation |
| — | `label`, `style` on edges | the semantic intent of a line (0.1) |
| — | `line`, `ends` on edges (0.2) | the drawn line formation and endpoint glyphs |
| — | `labels[]` on edges (0.2) | positioned edge labels |
| — | `link` on nodes and edges (0.2) | the `<a href>` anchor wrapping the ink |

## 6. SVG output constraints (SVG Tiny 1.2 / RFC 7996)

Rendered DIM SVG is static SVG Tiny 1.2 (`version="1.2"
baseProfile="tiny"`) and must pass the claricle `svg_1_2_rfc` profile lens
(`claricle conform --profile svg_1_2_rfc`, the `svg_conform`
`config/profiles/svg_1_2_rfc.yml` profile) with zero errors.

- **Endpoint glyphs are primitives.** The `open-circle` and `open-arrow`
  ends of section 3.5 are emitted as `circle` and `polyline`/`path`
  elements at the route endpoints. A DIM 0.2 renderer does not emit a
  `<marker>` element or `marker-*` properties (the profile allows neither).
- **Generic font families only.** Text uses `serif`, `sans-serif`,
  `monospace`, or `inherit`; the profile does not admit named font
  families or font stacks.
- **No `overflow` root attribute, no `data-*` attributes.** The default
  output carries neither; opt-in metadata injection is a separate
  renderer option and is not used for DIM 0.2 fixtures.
- **Accessibility.** The root `<svg>` carries `role="img"`; document
  `title` and `description` become the `<title>` and `<desc>` children,
  and ARIA references are emitted when the metadata is present. Links
  are `<a href="...">` anchors wrapping ink.

## 7. What DIM deliberately does not carry

DIM carries no pixel styling: colors, fonts, and stroke widths belong to
the renderer and its themes, so that one document draws consistently in
every theme and the rendering remains a function of the triple in
section 4. The formation vocabulary (`shape`, `stroke`, `bars`, `frame`,
`divider`, `line`, `ends`, label `side`) names what is drawn, never a
pixel value. DIM carries no layout results, because positions that
arrive with a document would silently break the reproducibility contract.
DIM carries no parser semantics: a DIM document never encodes "this node
is an xsd:complexType" or "this edge is an EXPRESS subtype" — it encodes
the drawn formation the model tool derived from that fact. DIM carries
no executable behavior: a `link` is a plain `href`, and callbacks,
scripts, and event handlers are never executed.
