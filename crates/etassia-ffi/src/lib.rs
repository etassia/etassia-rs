//! C ABI: etassia_render / etassia_detect / etassia_free.
//!
//! Every call returns a heap buffer the caller releases with `etassia_free`.
//! `status` (out) is 0 on success (buffer = SVG / type name), 1 on error
//! (buffer = JSON `{class,message,line,col}`; class "Unported" means use the
//! Ruby fallback). `out_len` receives the byte length (buffer is also NUL-terminated).
use etassia::{Error, RenderOptions};
use std::ffi::CStr;
use std::os::raw::{c_char, c_int};

#[repr(C)]
pub struct EtassiaBuf {
    pub ptr: *mut u8,
    pub len: usize,
    pub status: c_int,
}

fn into_buf(r: Result<String, Error>) -> EtassiaBuf {
    let (mut bytes, status) = match r {
        Ok(s) => (s.into_bytes(), 0),
        Err(e) => (e.to_json().into_bytes(), 1),
    };
    let len = bytes.len();
    bytes.push(0);
    let boxed = bytes.into_boxed_slice();
    EtassiaBuf {
        ptr: Box::into_raw(boxed) as *mut u8,
        len,
        status,
    }
}

unsafe fn src<'a>(ptr: *const c_char, len: usize) -> Result<&'a str, Error> {
    if ptr.is_null() {
        return Err(Error::Parse {
            class: "InvalidArgument".into(),
            message: "null source".into(),
            line: 0,
            col: 0,
        });
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr as *const u8, len)).map_err(|e| {
        Error::Parse {
            class: "InvalidEncoding".into(),
            message: e.to_string(),
            line: 0,
            col: 0,
        }
    })
}

fn options(opts_json: *const c_char) -> Result<RenderOptions, Error> {
    if opts_json.is_null() {
        return Ok(RenderOptions::default());
    }
    let text = unsafe { CStr::from_ptr(opts_json) }.to_str().map_err(|e| Error::Parse {
        class: "InvalidEncoding".into(),
        message: e.to_string(),
        line: 0,
        col: 0,
    })?;
    RenderOptions::from_json(text)
}

/// Render `src` (UTF-8, `len` bytes) with optional JSON render options.
///
/// `opts_json` may be NULL, or a NUL-terminated JSON object with `notation`,
/// `theme`, `layout_engine`, `today`, and `verbose` fields. Unsupported
/// options return an `Unported` error for the Ruby fallback.
///
/// # Safety
/// `src_ptr` must point to `len` readable bytes; `opts_json` NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn etassia_render(
    src_ptr: *const c_char,
    len: usize,
    opts_json: *const c_char,
) -> EtassiaBuf {
    into_buf(
        src(src_ptr, len)
            .and_then(|source| options(opts_json).map(|opts| (source, opts)))
            .and_then(|(source, opts)| {
                let metadata = opts.metadata;
                etassia::render_with_options(source, &opts).map(|svg| {
                    if metadata {
                        etassia_dim::inject_metadata(&svg, "rust", etassia::VERSION)
                    } else {
                        svg
                    }
                })
            }),
    )
}

/// Report the version triple (DIM document version, elkr layout engine
/// version and algorithm, and renderer runtime version) as a JSON object.
#[no_mangle]
pub extern "C" fn etassia_version() -> EtassiaBuf {
    into_buf(Ok(etassia_dim::version_triple_json("rust", etassia::VERSION)))
}

/// Alias of `etassia_version` for callers naming the triple explicitly.
#[no_mangle]
pub extern "C" fn etassia_version_triple() -> EtassiaBuf {
    etassia_version()
}

/// Detect the diagram type name of `src`.
///
/// # Safety
/// `src_ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn etassia_detect(src_ptr: *const c_char, len: usize) -> EtassiaBuf {
    into_buf(src(src_ptr, len).and_then(|s| {
        etassia::detect(s).ok_or_else(|| Error::Parse {
            class: "DiagramTypeError".into(),
            message: "cannot detect diagram type".into(),
            line: 0,
            col: 0,
        })
    }))
}

fn dim_src<'a>(ptr: *const c_char, len: usize) -> Result<&'a str, etassia_dim::DimError> {
    if ptr.is_null() {
        return Err(etassia_dim::DimError::Json("null source".into()));
    }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr as *const u8, len) })
        .map_err(|e| etassia_dim::DimError::Json(e.to_string()))
}

/// Render a DIM 0.1 or 0.2 document (UTF-8, `len` bytes) to SVG. Same
/// buffer contract as `etassia_render`; errors carry the classes
/// `DimError`, `Unsupported`, and `LayoutError`. The export is additive:
/// existing consumers of the three original functions are unaffected.
///
/// # Safety
/// `src_ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn etassia_render_dim(src_ptr: *const c_char, len: usize) -> EtassiaBuf {
    into_buf_dim(dim_src(src_ptr, len).and_then(etassia_dim::render))
}

/// Release a buffer returned by this library.
///
/// # Safety
/// `buf` must come from an `etassia_*` export returning `EtassiaBuf`, freed at most once.
#[no_mangle]
pub unsafe extern "C" fn etassia_free(buf: EtassiaBuf) {
    if !buf.ptr.is_null() {
        drop(Box::from_raw(std::slice::from_raw_parts_mut(
            buf.ptr,
            buf.len + 1,
        )));
    }
}

fn into_buf_dim(r: Result<String, etassia_dim::DimError>) -> EtassiaBuf {
    let (mut bytes, status) = match r {
        Ok(s) => (s.into_bytes(), 0),
        Err(e) => (e.to_json().into_bytes(), 1),
    };
    let len = bytes.len();
    bytes.push(0);
    let boxed = bytes.into_boxed_slice();
    EtassiaBuf {
        ptr: Box::into_raw(boxed) as *mut u8,
        len,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_unported_then_free() {
        let s = "pie\n  \"a\": 1\n";
        let buf = unsafe { etassia_render(s.as_ptr() as *const c_char, s.len(), std::ptr::null()) };
        let body = unsafe {
            std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len))
                .unwrap()
                .to_string()
        };
        // Either SVG (status 0) or a JSON error (status 1); both must be well-formed.
        if buf.status == 0 {
            assert!(body.starts_with("<svg"));
        } else {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert!(v["class"].is_string());
        }
        unsafe { etassia_free(buf) };
    }

    #[test]
    fn render_options_theme_and_invalid_json() {
        let source = "flowchart TD\n  A --> B\n";
        let opts = std::ffi::CString::new(r#"{"theme":"dark"}"#).unwrap();
        let default = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), std::ptr::null()) };
        let dark = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), opts.as_ptr()) };
        assert_eq!(default.status, 0);
        assert_eq!(dark.status, 0);
        let body = |buf: EtassiaBuf| unsafe {
            let text = std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap().to_string();
            etassia_free(buf);
            text
        };
        let default_svg = body(default);
        let dark_svg = body(dark);
        assert_ne!(default_svg, dark_svg);
        assert!(dark_svg.contains("#2d2d30"));
        let bad = std::ffi::CString::new("{bad").unwrap();
        let err = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), bad.as_ptr()) };
        assert_eq!(err.status, 1);
        let err_body = body(err);
        assert!(err_body.contains("InvalidArgument"));
        let unsupported = std::ffi::CString::new(r#"{"layout_engine":"elk"}"#).unwrap();
        let unported = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), unsupported.as_ptr()) };
        assert_eq!(unported.status, 1);
        let unported_body = body(unported);
        assert!(unported_body.contains("Unported"));
    }

    #[test]
    fn metadata_option_injects_hash_and_triple() {
        let source = "flowchart TD\n  A --> B\n";
        let opts = std::ffi::CString::new(r#"{"metadata":true}"#).unwrap();
        let default = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), std::ptr::null()) };
        let meta = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), opts.as_ptr()) };
        assert_eq!(default.status, 0);
        assert_eq!(meta.status, 0);
        let body = |buf: EtassiaBuf| unsafe {
            let text = std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap().to_string();
            etassia_free(buf);
            text
        };
        let plain = body(default);
        let with_meta = body(meta);
        assert!(!plain.contains("data-etassia-svg-sha256"));
        assert!(with_meta.contains("data-etassia-svg-sha256=\""));
        assert!(with_meta.contains("data-etassia-version-triple=\""));
        assert!(with_meta.contains("data-etassia-version-triple=\"{&quot;document&quot;:&quot;0.2&quot;"));
        assert!(with_meta[with_meta.find("data-etassia-svg-sha256").unwrap()..].len() > 64);
    }

    #[test]
    fn max_source_bytes_returns_structured_limit_error() {
        let source = "flowchart TD\n  A --> B\n";
        let opts = std::ffi::CString::new(r#"{"max_source_bytes":4}"#).unwrap();
        let buf = unsafe { etassia_render(source.as_ptr() as *const c_char, source.len(), opts.as_ptr()) };
        assert_eq!(buf.status, 1);
        let body = unsafe {
            let text = std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap().to_string();
            etassia_free(buf);
            text
        };
        assert!(body.contains("LimitError"));
        assert!(body.contains("max_source_bytes"));
    }

    #[test]
    fn version_reports_the_documented_triple() {
        let buf = etassia_version();
        assert_eq!(buf.status, 0);
        let body = unsafe {
            let text = std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap().to_string();
            etassia_free(buf);
            text
        };
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["document"], "0.2");
        assert_eq!(v["layout_engine"], "elkr");
        assert_eq!(v["layout_engine_version"], etassia_dim::ELKR_VERSION);
        assert_eq!(v["algorithm"], "layered");
        assert_eq!(v["renderer"], "etassia");
        assert_eq!(v["renderer_version"], etassia::VERSION);
        assert_eq!(v["triple"]["layout_engine"]["name"], "elkr");
        assert_eq!(v["triple"]["renderer"]["version"], etassia::VERSION);
    }

    #[test]
    fn null_source_is_error() {
        let buf = unsafe { etassia_render(std::ptr::null(), 0, std::ptr::null()) };
        assert_eq!(buf.status, 1);
        unsafe { etassia_free(buf) };
    }

    #[test]
    fn dim_document_renders_over_the_abi() {
        let doc = r#"{
          "dim": "0.1", "notation": "generic",
          "graph": {
            "id": "root",
            "layoutOptions": {"elk.algorithm": "layered", "elk.direction": "RIGHT"},
            "children": [
              {"id": "n1", "width": 120, "height": 60,
               "content": [{"kind": "label", "text": "Person", "role": "title"}]},
              {"id": "n2", "width": 120, "height": 60,
               "content": [{"kind": "label", "text": "Address", "role": "title"}]}
            ],
            "edges": [
              {"id": "e1", "sources": ["n1"], "targets": ["n2"],
               "style": "association", "label": {"text": "lives at"}}
            ]
          }
        }"#;
        let buf = unsafe { etassia_render_dim(doc.as_ptr() as *const c_char, doc.len()) };
        assert_eq!(buf.status, 0, "DIM render failed");
        let body =
            unsafe { std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap() };
        assert!(body.starts_with("<svg"));
        assert!(body.contains(">Person<"));
        assert!(body.contains(">lives at<"));
        // the laid-out second node carries its coordinates
        assert!(body.contains(r#"<g id="n2">"#));
        unsafe { etassia_free(buf) };
    }

    #[test]
    fn dim_0_2_document_renders_over_the_abi() {
        let doc = r#"{
          "dim": "0.2", "notation": "express-g",
          "title": "EXPRESS-G example",
          "description": "entity with an attribute",
          "graph": {
            "id": "root",
            "layoutOptions": {"elk.algorithm": "layered", "elk.direction": "DOWN"},
            "children": [
              {"id": "entity-person", "shape": "rect", "width": 120, "height": 40,
               "link": {"href": "1"},
               "content": [{"kind": "label", "text": "person", "role": "title"}]},
              {"id": "type-STRING", "shape": "rect", "bars": "right", "width": 110, "height": 40,
               "content": [{"kind": "label", "text": "STRING", "role": "title"}]}
            ],
            "edges": [
              {"id": "attr-name", "sources": ["entity-person"], "targets": ["type-STRING"],
               "line": "solid", "ends": {"target": "open-circle"},
               "labels": [{"text": "name", "placement": "source", "side": "right"}]}
            ]
          }
        }"#;
        let buf = unsafe { etassia_render_dim(doc.as_ptr() as *const c_char, doc.len()) };
        assert_eq!(buf.status, 0, "DIM 0.2 render failed");
        let body =
            unsafe { std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap() };
        assert!(body.starts_with("<svg"));
        assert!(body.contains("<title>EXPRESS-G example</title>"));
        assert!(body.contains("<desc>entity with an attribute</desc>"));
        assert!(body.contains("<a href=\"1\">"));
        assert!(body.contains("<circle "));
        assert!(!body.contains("<marker"));
        unsafe { etassia_free(buf) };
    }

    #[test]
    fn dim_wrong_version_is_unsupported() {
        let doc = r#"{"dim": "9.9", "notation": "generic", "graph": {"id": "root"}}"#;
        let buf = unsafe { etassia_render_dim(doc.as_ptr() as *const c_char, doc.len()) };
        assert_eq!(buf.status, 1);
        let body =
            unsafe { std::str::from_utf8(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap() };
        assert!(body.contains("\"Unsupported\""));
        unsafe { etassia_free(buf) };
    }

    #[test]
    fn dim_determinism_over_the_abi() {
        let doc = r#"{"dim":"0.1","notation":"generic","graph":{"id":"root","children":[{"id":"a","width":60,"height":40},{"id":"b","width":60,"height":40}],"edges":[{"id":"e","sources":["a"],"targets":["b"]}]}}"#;
        let b1 = unsafe { etassia_render_dim(doc.as_ptr() as *const c_char, doc.len()) };
        let b2 = unsafe { etassia_render_dim(doc.as_ptr() as *const c_char, doc.len()) };
        let s1 = unsafe {
            std::str::from_utf8(std::slice::from_raw_parts(b1.ptr, b1.len))
                .unwrap()
                .to_string()
        };
        let s2 = unsafe {
            std::str::from_utf8(std::slice::from_raw_parts(b2.ptr, b2.len))
                .unwrap()
                .to_string()
        };
        assert_eq!(s1, s2);
        unsafe { etassia_free(b1) };
        unsafe { etassia_free(b2) };
    }
}
