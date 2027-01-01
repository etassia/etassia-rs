//! Import-free wasm32 surface for the TypeScript binding (`bindings/ts`).
//!
//! Plain C-ABI exports over linear memory, no wasm-bindgen: the host copies the
//! UTF-8 source in with `etassia_alloc`, calls `etassia_render` / `etassia_detect`,
//! then reads the result through `etassia_result_ptr` / `etassia_result_len`.
//! Rendering happens entirely here, so number formatting is the Rust formatter's.
//! Status 0 = SVG / type name; 1 = JSON `{class,message,line,col}` (class
//! "Unported" means the caller should use the Ruby fallback).
use etassia::Error;
use etassia_dim::DimError;
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn store(r: Result<String, Error>) -> i32 {
    let (bytes, status) = match r {
        Ok(s) => (s.into_bytes(), 0),
        Err(e) => (e.to_json().into_bytes(), 1),
    };
    RESULT.with(|b| *b.borrow_mut() = bytes);
    status
}

fn store_dim(r: Result<String, DimError>) -> i32 {
    let (bytes, status) = match r {
        Ok(s) => (s.into_bytes(), 0),
        Err(e) => (e.to_json().into_bytes(), 1),
    };
    RESULT.with(|b| *b.borrow_mut() = bytes);
    status
}

fn parse_err(class: &str, message: String) -> Error {
    Error::Parse { class: class.into(), message, line: 0, col: 0 }
}

unsafe fn src<'a>(ptr: *const u8, len: usize) -> Result<&'a str, Error> {
    if ptr.is_null() {
        return Err(parse_err("InvalidArgument", "null source".into()));
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len))
        .map_err(|e| parse_err("InvalidEncoding", e.to_string()))
}

/// Allocate `len` bytes of linear memory for the host to fill.
#[no_mangle]
pub extern "C" fn etassia_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Release a buffer from `etassia_alloc`.
///
/// # Safety
/// `ptr`/`len` must be exactly a prior `etassia_alloc(len)`, freed once.
#[no_mangle]
pub unsafe extern "C" fn etassia_dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// Render the UTF-8 source at `ptr`/`len`. Returns the status.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn etassia_render(ptr: *const u8, len: usize) -> i32 {
    store(src(ptr, len).and_then(etassia::render))
}

/// Render with a UTF-8 JSON options object at `opts_ptr`/`opts_len`.
/// Unsupported option values return an `Unported` error for the Ruby fallback.
///
/// # Safety
/// `ptr` and `opts_ptr` must point to their respective readable byte lengths.
#[no_mangle]
pub unsafe extern "C" fn etassia_render_options(
    ptr: *const u8,
    len: usize,
    opts_ptr: *const u8,
    opts_len: usize,
) -> i32 {
    let opts = if opts_ptr.is_null() || opts_len == 0 {
        Ok(etassia::RenderOptions::default())
    } else {
        std::str::from_utf8(std::slice::from_raw_parts(opts_ptr, opts_len))
            .map_err(|e| parse_err("InvalidEncoding", e.to_string()))
            .and_then(etassia::RenderOptions::from_json)
    };
    store(
        src(ptr, len)
            .and_then(|source| opts.map(|options| (source, options)))
            .and_then(|(source, options)| {
                let metadata = options.metadata;
                etassia::render_with_options(source, &options).map(|svg| {
                    if metadata {
                        etassia_dim::inject_metadata(&svg, "rust", etassia::VERSION)
                    } else {
                        svg
                    }
                })
            }),
    )
}

/// Report the version triple as a JSON object in the result buffer.
#[no_mangle]
pub extern "C" fn etassia_version() -> i32 {
    store(Ok(etassia_dim::version_triple_json("rust", etassia::VERSION)))
}

/// Alias of `etassia_version` for callers naming the triple explicitly.
#[no_mangle]
pub extern "C" fn etassia_version_triple() -> i32 {
    etassia_version()
}

/// Detect the diagram type. Returns the status.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn etassia_detect(ptr: *const u8, len: usize) -> i32 {
    store(src(ptr, len).and_then(|s| {
        etassia::detect(s)
            .ok_or_else(|| parse_err("DiagramTypeError", "cannot detect diagram type".into()))
    }))
}

/// Render a DIM 0.1 or 0.2 document at `ptr`/`len`. Returns the status.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn etassia_render_dim(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() {
        return store_dim(Err(DimError::Json("null source".into())));
    }
    let text = std::str::from_utf8(std::slice::from_raw_parts(ptr, len))
        .map_err(|e| DimError::Json(e.to_string()));
    store_dim(text.and_then(etassia_dim::render))
}

#[no_mangle]
pub extern "C" fn etassia_result_ptr() -> *const u8 {
    RESULT.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn etassia_result_len() -> usize {
    RESULT.with(|b| b.borrow().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_option_injects_attributes() {
        let src = b"flowchart TD\n  A --> B\n";
        let opts = br#"{"metadata":true}"#;
        let plain = unsafe { etassia_render(src.as_ptr(), src.len()) };
        assert_eq!(plain, 0);
        let plain_body = result_text();
        let status = unsafe {
            etassia_render_options(src.as_ptr(), src.len(), opts.as_ptr(), opts.len())
        };
        assert_eq!(status, 0);
        let body = result_text();
        assert!(!plain_body.contains("data-etassia-svg-sha256"));
        assert!(body.contains("data-etassia-svg-sha256=\""));
        assert!(body.contains("data-etassia-version-triple=\""));
    }

    #[test]
    fn dim_0_2_document_renders() {
        let doc = br##"{
          "dim": "0.2", "notation": "express-g", "title": "EXPRESS-G example",
          "graph": {
            "id": "root",
            "children": [
              {"id": "a", "shape": "ellipse", "width": 120, "height": 40,
               "content": [{"kind": "label", "text": "sc_person", "role": "title"}]},
              {"id": "b", "shape": "rect", "width": 100, "height": 40,
               "content": [{"kind": "label", "text": "person", "role": "title"}]}
            ],
            "edges": [
              {"id": "e", "sources": ["a"], "targets": ["b"],
               "line": "dashed", "ends": {"target": "open-arrow"}}
            ]
          }
        }"##;
        let status = unsafe { etassia_render_dim(doc.as_ptr(), doc.len()) };
        assert_eq!(status, 0);
        let body = result_text();
        assert!(body.contains("<title>EXPRESS-G example</title>"));
        assert!(body.contains("<ellipse "));
        assert!(body.contains("<polyline "));
        assert!(!body.contains("<marker"));
    }

    #[test]
    fn max_source_bytes_reports_limit_error() {
        let src = b"flowchart TD\n  A --> B\n";
        let opts = br#"{"max_source_bytes":4}"#;
        let status = unsafe {
            etassia_render_options(src.as_ptr(), src.len(), opts.as_ptr(), opts.len())
        };
        assert_eq!(status, 1);
        let body = result_text();
        assert!(body.contains("LimitError"));
    }

    fn result_text() -> String {
        let ptr = etassia_result_ptr();
        let len = etassia_result_len();
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8(bytes.to_vec()).unwrap()
    }
}
