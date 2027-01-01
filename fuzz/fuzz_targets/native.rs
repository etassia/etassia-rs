#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = etassia::detect(text);
        let _ = etassia::render(text);
        let opts = etassia::RenderOptions {
            metadata: true,
            max_source_bytes: Some(4096),
            ..etassia::RenderOptions::default()
        };
        let _ = etassia::render_with_options(text, &opts);
    }
});
