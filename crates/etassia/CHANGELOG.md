# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Other

- Release v0.3.0 by @[object]
- Add DOT fidelity goldens, cluster/HTML/edge-label support and flowchart label parity by @[object]
- Skip PARG parse assertion for DOT notation goldens by @[object]
- Render ER entity css_styles from style statements by @[object]
- Sync Mermaid PARG artifact, C4 element params and refreshed c4/state goldens by @[object]
- Extend ELK golden parity coverage to all placement-capable types and DIM layout features ([#116](https://github.com/etassia/etassia-rs/pull/116)) by @[object]
- Expose structured LimitError and max_source_bytes limit through ABI and wasm ([#114](https://github.com/etassia/etassia-rs/pull/114)) by @[object]
- Add deterministic fuzz smoke tests for native parsers, DOT and DIM ([#112](https://github.com/etassia/etassia-rs/pull/112)) by @[object]
- Add opt-in SVG metadata across core, FFI and wasm ([#108](https://github.com/etassia/etassia-rs/pull/108)) by @[object]

### Other

- Add DOT fidelity goldens, cluster/HTML/edge-label support and flowchart label parity by @[object]
- Skip PARG parse assertion for DOT notation goldens by @[object]
- Render ER entity css_styles from style statements by @[object]
- Sync Mermaid PARG artifact, C4 element params and refreshed c4/state goldens by @[object]
- Extend ELK golden parity coverage to all placement-capable types and DIM layout features ([#116](https://github.com/etassia/etassia-rs/pull/116)) by @[object]
- Expose structured LimitError and max_source_bytes limit through ABI and wasm ([#114](https://github.com/etassia/etassia-rs/pull/114)) by @[object]
- Add deterministic fuzz smoke tests for native parsers, DOT and DIM ([#112](https://github.com/etassia/etassia-rs/pull/112)) by @[object]
- Add opt-in SVG metadata across core, FFI and wasm ([#108](https://github.com/etassia/etassia-rs/pull/108)) by @[object]

### Other

- Map additional Mermaid themeVariables keys ([#102](https://github.com/etassia/etassia-rs/pull/102)) by @[object]
- Accept DOT rank=same blocks in Rust translator ([#101](https://github.com/etassia/etassia-rs/pull/101)) by @[object]
- Support DOT HTML labels and quoted node ports in Rust ([#100](https://github.com/etassia/etassia-rs/pull/100)) by @[object]
- Honor frontmatter config.theme in Rust ([#99](https://github.com/etassia/etassia-rs/pull/99)) by @[object]
- Map Mermaid 13 theme aliases to built-in themes ([#98](https://github.com/etassia/etassia-rs/pull/98)) by @[object]
- Apply Mermaid themeVariables color overrides in Rust ([#97](https://github.com/etassia/etassia-rs/pull/97)) by @[object]
- Honor Mermaid fontFamily init directives and strip flowchart preamble ([#96](https://github.com/etassia/etassia-rs/pull/96)) by @[object]
- Honor Mermaid theme init directives in Rust ([#95](https://github.com/etassia/etassia-rs/pull/95)) by @[object]
- Emit anchors for PlantUML link text elements ([#88](https://github.com/etassia/etassia-rs/pull/88)) by @[object]
- Add Graphviz DOT notation with deterministic flowchart rendering ([#87](https://github.com/etassia/etassia-rs/pull/87)) by @[object]
- Report the version triple through the C ABI and wasm ([#86](https://github.com/etassia/etassia-rs/pull/86)) by @[object]
- Add render options and theme-aware native rendering ([#84](https://github.com/etassia/etassia-rs/pull/84)) by @[object]

### Other

- Fail golden parity on any unported non-fallback type ([#81](https://github.com/etassia/etassia-rs/pull/81)) by @[object]
- Emit SVG anchors for Mermaid link and click URLs ([#80](https://github.com/etassia/etassia-rs/pull/80)) by @[object]
- Mirror accessibility metadata and role="img" in Rust SVG output ([#79](https://github.com/etassia/etassia-rs/pull/79)) by @[object]
- Sync ER and class lollipop grammar artifact ([#78](https://github.com/etassia/etassia-rs/pull/78)) by @[object]
- Sync the radar ID grammar fix into the Mermaid artifact ([#77](https://github.com/etassia/etassia-rs/pull/77)) by @[object]
- Move to parsanol 1.8.37 and re-sync the PARG artifacts ([#74](https://github.com/etassia/etassia-rs/pull/74)) by @[object]

### Other

- Separate the sequence lane's class check from the class lane's by @[object]
- Recentre right edge, edge activation direction, nested picture splice by @[object]
- Route Mermaid sequence bodies first; add 95 PlantUML sequence goldens by @[object]
- Boxed member move, teoz fonts, ref pad, bar order, svg marks by @[object]
- Arrow backtracking, paint/text roles, numbering bold, colour table by @[object]
- Sequence reader: case flags, fill names, arrow backtracking by @[object]
- Port the PlantUML sequence renderer to native Rust by @[object]
- Drop the class port's unused scaffolding and dead code by @[object]
- Fix title rows, %g rounding and qualified spread; all 37 class goldens byte-identical by @[object]
- Fix the %g digit path, junction ranks and frame bounds; 27 cases byte-identical by @[object]
- Place and draw the class scene, byte-identical on the first ten cases by @[object]
- Place and draw the class scene, byte-identical on the first ten cases by @[object]
- Drop the shadowing class_puml stub file by @[object]
- Read the class diagram from its source, line by line as the Ruby reader does by @[object]
- Wire the class lane through detect, the plantuml artifact and a declining stub by @[object]
- Port the PlantUML state notation to byte-identical Rust by @[object]
- Port the PlantUML activity notation to byte-identical Rust by @[object]
- Port the Tree mindmap to byte-identical Rust by @[object]
- Swap the embedded plantuml artifact to the merged grammar main by @[object]
- Port the PlantUML gantt notation to byte-identical Rust by @[object]
- Upgrade the native parsanol-rs engine to 1.5.13 by @[object]
- Swap the embedded artifacts to native parsanol 1.5.12 by @[object]
- Port the timing notation to byte-identical Rust by @[object]
- Carry the use case notation on the shared NodeGraph engine by @[object]
- Port the component notation and its archimate path to byte-identical Rust by @[object]
- Restore the ditaa port's parity with the merged Ruby renderer by @[object]
- Port the ditaa shape pipeline to byte-identical Rust by @[object]
- Wire the ditaa lane through detect and the plantuml artifact by @[object]
- Close the flowchart and state sync debt, and restore the CRLF contract by @[object]
- Render the composite state canvases instead of declining them by @[object]
- Tag the state renderer's decline sites and aim the reasons probe by @[object]
- Render PlantUML git panels natively, byte-identical to Ruby by @[object]
- The state grammar's directives ride the artifact by @[object]
- Lift parsanol to 1.5 by @[object]
