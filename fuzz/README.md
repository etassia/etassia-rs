# Etassia fuzz targets

`cargo-fuzz` targets for the native Mermaid/PlantUML/DOT parsers/renderer and
the DIM reader:

```sh
cargo fuzz run native
cargo fuzz run dot
cargo fuzz run dim
```

Panic-free guarantee: all public Rust entry points (`detect`, `render`,
`render_with_options`, and `etassia_dim::render`) return typed errors for
invalid input; the deterministic fuzz smoke suite in
`crates/etassia/tests/fuzz_smoke.rs` and `crates/etassia-dim/tests/fuzz_smoke.rs`
runs in CI as a fast corpus. Resource limits are enforced before parsing:
`max_source_bytes` (render option) and the 16 MiB default source bound for
both render and DIM return a structured `LimitError` (`{class,message,line,col}`).
