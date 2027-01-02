# etassia-ffi — C ABI

`etassia-ffi` builds a `cdylib` (`libetassia_ffi.dylib` / `.so`, `etassia_ffi.dll`)
exposing three functions over `etassia-core`. Build with `cargo build -p etassia-ffi`.

## Functions

```c
typedef struct { uint8_t *ptr; size_t len; int status; } EtassiaBuf;

EtassiaBuf etassia_render(const char *src, size_t len, const char *opts_json); // opts_json: JSON object or NULL
EtassiaBuf etassia_detect(const char *src, size_t len);
EtassiaBuf etassia_version(void);
EtassiaBuf etassia_version_triple(void);  // alias of etassia_version
void      etassia_free(EtassiaBuf buf);  // release each returned buffer exactly once
```

- `src` is UTF-8 with `len` bytes. It need not be NUL-terminated.
- `opts_json` is NULL or a NUL-terminated UTF-8 JSON object carrying render
  options: `notation` (`"mermaid"`/`"plantuml"`), `theme` (built-in theme
  name), `layout_engine` (`"grid"`), `today` (ISO date), and `verbose`.
  Values the Rust renderer cannot reproduce byte-identically return an
  `Unported` error so the Ruby fallback keeps the call.
- `etassia_version` / `etassia_version_triple` report the DIM SPEC §4
  version triple as compact JSON: `document`/`dim` (`"0.2"`), `layout_engine`
  (`"elkr"`), `layout_engine_version`, `algorithm` (`"layered"`), `renderer`
  (`"etassia"`), `renderer_version`, `runtime`, and a nested `triple` object.
- Each call returns a heap buffer. Read `len` bytes from `ptr`, then call
  `etassia_free` on the same struct. Do not free twice; do not free with `free()`.
- `ptr` holds `len` bytes plus a trailing NUL, so C strings are safe too.

## Status and payload

| `status` | `ptr`/`len` contains |
|---|---|
| `0` | success: SVG text (`etassia_render`) or diagram type name (`etassia_detect`) |
| `1` | error: JSON `{"class", "message", "line", "col"}` |

Error classes seen by callers:

| `class` | Meaning | Caller action |
|---|---|---|
| `Unported` | The Rust core does not yet port this diagram or construct (`message` names it, e.g. `"sankey"`). | Fall back to the Ruby renderer. |
| `DiagramTypeError` | `etassia_detect` found no diagram type. | Report an error. |
| `InvalidArgument` | `src` is NULL or `opts_json` is malformed. | Report an error. |
| `InvalidEncoding` | `src` is not valid UTF-8. | Report an error. |
| `ParseError` | Source is malformed. `line`/`col` are 1-based. | Report an error. |

`Unported` is the only class that means "try another renderer". Every other
error is final.

## Ruby binding

The [`etassia`](https://github.com/etassia/etassia) gem ships the Ruby binding
in `lib/etassia/native.rb` and bundles this library in its platform gems. It
loads the library through `ffi`:

1. `ENV["ETASSIA_NATIVE_LIB"]`, an exact file path. When set, nothing else is searched.
2. `lib/etassia/native/` inside the installed platform gem.
3. `target/release/`, `target/debug/` or `tmp/engine/target/release/` in a checkout.

`Etassia::Native.render(src)` returns the SVG from the library. It falls back to a
pure-Ruby callable (default: `Etassia.render`) when no library is found or the call
returns `Unported`.

## Ownership

The C ABI is a contract. Changing a function signature, the `EtassiaBuf` layout, or an
error `class` string breaks the binding. Update this file and the Ruby binding in the
same change.
