#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let body = String::from_utf8_lossy(data);
    let source = format!("digraph G {{\n{body}\n}}\n");
    let _ = etassia::render_with_options(
        &source,
        &etassia::RenderOptions {
            max_source_bytes: Some(8192),
            ..etassia::RenderOptions::default()
        },
    );
});
