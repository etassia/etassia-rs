//! Deterministic fuzz smoke for the DIM reader: arbitrary JSON-ish bytes
//! must return an error, never panic.

fn lcg(state: &mut u64) -> u8 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 33) as u8
}

#[test]
fn random_dim_documents_never_panic() {
    let mut state = 0x123456789abcdef0u64;
    let alphabet = b"{}[]\"':,. dimnotationgraphchildren0.1xyz\\\n";
    for seed in [
        "{\"dim\":\"0.1\",\"notation\":\"generic\",\"graph\":{\"id\":\"root\"}}",
        "{\"dim\":\"0.1\",\"notation\":\"express-g\",\"graph\":{\"id\":\"root\",\"children\":[{\"id\":\"a\"}]}}",
        "{\"dim\":\"0.2\",\"notation\":\"express-g\",\"graph\":{\"id\":\"root\",\"children\":[{\"id\":\"a\",\"shape\":\"ellipse\",\"bars\":\"left\",\"frame\":\"dashed\",\"link\":{\"href\":\"1\"}}],\"edges\":[{\"id\":\"e\",\"sources\":[\"a\"],\"targets\":[\"a\"],\"line\":\"thick\",\"ends\":{\"target\":\"open-circle\"},\"labels\":[{\"text\":\"x\",\"placement\":0.5,\"side\":\"right\"}]}]}}",
        "not json",
    ] {
        let _ = etassia_dim::render(seed);
    }
    for _ in 0..256 {
        let len = (lcg(&mut state) % 80) as usize;
        let s: Vec<u8> = (0..len)
            .map(|_| alphabet[(lcg(&mut state) as usize) % alphabet.len()])
            .collect();
        let text = String::from_utf8_lossy(&s);
        let _ = etassia_dim::render(&text);
    }
}
