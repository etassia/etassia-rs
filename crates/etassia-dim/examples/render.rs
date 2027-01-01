//! Render a DIM document to SVG on stdout:
//!     cargo run -p etassia-dim --example render -- docs/dim/examples/express-as-dim.json

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: render <dim-document.json>");
    let input = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    match etassia_dim::render(&input) {
        Ok(svg) => print!("{svg}"),
        Err(e) => {
            eprintln!("render failed: {e}");
            std::process::exit(1);
        }
    }
}
