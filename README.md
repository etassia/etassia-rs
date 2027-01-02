# etassia-rs
Rust runtime for etassia

_Etassia_ comes from the Greek ἐκτάσσω, "drawn up in formation".

The bindings live in their own repositories: Python
([etassia/etassia-py](https://github.com/etassia/etassia-py)), TypeScript
([etassia/etassia-ts](https://github.com/etassia/etassia-ts)), and Ruby — the
`etassia` gem, which bundles this engine in its platform builds
([etassia/etassia](https://github.com/etassia/etassia)).

## RELEASING

- **`etassia` (crates.io)**: `.github/workflows/release-plz.yml` opens the
  release PR from the conventional commits; merging it publishes the crate.
- **RubyGems**: the Ruby gem (with the native engine in its platform
  variants) is released from
  [etassia/etassia](https://github.com/etassia/etassia) through its release
  workflow; this repository no longer publishes a separate Ruby binding gem.

## DEVELOPMENT

`.github/workflows/ci.yml` generates the goldens with Ruby on each runner OS
(the corpus follows `Math.*` semantics, so Rust matches Ruby on the same
machine) and runs `cargo test --workspace` against them.

The byte-identity contract is therefore pinned per operating system: on one
OS, Rust and Ruby produce the same bytes for the same input and version
triple. Cross-OS byte identity is not currently claimed, because host `libm`
rounding of `Math.*` can move coordinates between macOS, Linux and Windows;
the DIM specification (`docs/dim/SPEC.md` §4) names the platform as part of
the pinned environment. Replacing the host-dependent arithmetic with a shared
implementation so one golden set serves every OS is tracked in etassia-rs#72.

## BENCHMARKS

`ruby benchmarks/bench.rb` times the release FFI library (`etassia-ffi`)
against the pure-Ruby reference on the golden corpus per diagram type and
rewrites `benchmarks/RESULTS.md` with median and p95 sums. It builds the
release library, runs each side in its own child process, and defaults
`ETASSIA_RUBY_ROOT` to the sibling `../etassia` checkout; override it for
another checkout, and set `BENCH_ITERATIONS` for more samples.

The workspace `[profile.release]` enables `opt-level = 3`, full LTO and one
codegen unit, so the same optimised code is used for `libetassia_ffi` and the
WebAssembly package. The wasm-vs-Mermaid 13 benchmark lives in the TypeScript
binding (`etassia-ts/scripts/benchmark.mjs`). The Ruby reference benchmark
against Mermaid 13's deterministic Node API lives in `etassia`
(`bundle exec rake benchmark:compare`).
