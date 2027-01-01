fn main() {
    for (example, golden) in [
        ("flowchart-as-dim.json", "flowchart-as-dim.svg"),
        ("express-as-dim.json", "express-as-dim.svg"),
        ("ports-layout-as-dim.json", "ports-layout-as-dim.svg"),
    ] {
        let path = format!("docs/dim/examples/{example}");
        let source = std::fs::read_to_string(&path).unwrap();
        let svg = etassia_dim::render(&source).unwrap();
        let out = format!("crates/etassia-dim/tests/golden/{golden}");
        std::fs::write(&out, svg).unwrap();
        println!("golden written: {out}");
    }
}
