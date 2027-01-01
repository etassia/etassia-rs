//! Deterministic fuzz smoke: random and structured inputs must never panic
//! the native parsers, the DOT translator or the renderer.

fn lcg(state: &mut u64) -> u8 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*state >> 33) as u8
}

fn samples() -> Vec<String> {
    let seeds = [
        "flowchart TD\n  A --> B\n",
        "digraph G { rankdir=LR; A -> B; }\n",
        "stateDiagram-v2\n[*] --> A\n",
        "sequenceDiagram\n A->>B: hi\n",
        "classDiagram\n class A\n",
        "erDiagram\n A ||--o{ B : x\n",
        "gantt\n section A\n task :a1, 2020-01-01, 3d\n",
        "pie\n \"a\": 1\n",
    ];
    let mut out: Vec<String> = seeds.iter().map(|s| s.to_string()).collect();
    let mut state = 0x9e3779b97f4a7c15u64;
    for _ in 0..256 {
        let len = (lcg(&mut state) % 64) as usize;
        let alphabet = b"{}[]<>\"'\\\n;:->|,. abcXYZ0123456789@%";
        let s: Vec<u8> = (0..len)
            .map(|_| alphabet[(lcg(&mut state) as usize) % alphabet.len()])
            .collect();
        out.push(String::from_utf8_lossy(&s).into_owned());
    }
    // Mutations of valid headers with arbitrary tails.
    for prefix in ["flowchart TD\n", "digraph G {", "stateDiagram-v2\n", "sequenceDiagram\n"] {
        for tail in ["", "A", "\"", "{[", "<TABLE>", "%%{init: {", "@@"] {
            out.push(format!("{prefix}{tail}"));
        }
    }
    out
}

#[test]
fn random_sources_never_panic() {
    for input in samples() {
        let _ = etassia::detect(&input);
        let _ = etassia::render(&input);
        let opts = etassia::RenderOptions {
            metadata: true,
            ..etassia::RenderOptions::default()
        };
        let _ = etassia::render_with_options(&input, &opts);
    }
}
