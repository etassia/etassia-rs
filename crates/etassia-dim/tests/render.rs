use std::path::PathBuf;

fn example() -> String {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../docs/dim/examples/flowchart-as-dim.json");
    std::fs::read_to_string(p).expect("the docs example is part of the repository")
}

#[test]
fn parses_the_specification_example() {
    let doc = etassia_dim::parse(&example()).expect("the example must parse");
    assert_eq!(doc.dim, "0.1");
    assert_eq!(doc.notation, "generic");
    assert_eq!(doc.graph.children.len(), 5);
}

#[test]
fn renders_the_example_to_svg() {
    let svg = etassia_dim::render(&example()).expect("render");
    assert!(svg.starts_with("<svg"));
    for id in ["a", "b", "c", "d", "e"] {
        assert!(
            svg.contains(&format!("<g id=\"{id}\">")),
            "node {id} missing"
        );
    }
    assert!(svg.contains(">Text<"), "the edge label must render");
    // layered RIGHT: the decision node sits in the middle layer
    let cx = svg.matches("<g id=\"c\">").count();
    assert_eq!(cx, 1);
}

#[test]
fn output_is_byte_deterministic() {
    let a = etassia_dim::render(&example()).unwrap();
    let b = etassia_dim::render(&example()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn golden_output_is_stable() {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/golden/flowchart-as-dim.svg");
    let golden = std::fs::read_to_string(&p).expect("the pinned golden exists");
    assert_eq!(etassia_dim::render(&example()).unwrap(), golden);
}

#[test]
fn wrong_version_is_unsupported() {
    let err = etassia_dim::parse(r#"{"dim":"9.9","notation":"g","graph":{"id":"r"}}"#)
        .expect_err("version mismatch must fail");
    assert!(err.to_string().contains("9.9"));
}

#[test]
fn hierarchical_documents_lay_out_their_children() {
    let doc = r#"{"dim":"0.1","notation":"g","graph":{"id":"r","layoutOptions":{"elk.algorithm":"layered","elk.direction":"RIGHT"},"children":[{"id":"p","children":[{"id":"q","width":40,"height":40}]},{"id":"s","width":40,"height":40}],"edges":[{"id":"ps","sources":["p"],"targets":["s"]}]}}"#;
    let parsed = etassia_dim::parse(doc).expect("hierarchy must parse");
    assert_eq!(parsed.graph.children[0].children.len(), 1);
    let svg = etassia_dim::render(doc).expect("render");
    // the compound sizes from its child (40 + 12 padding on each side)
    assert!(svg.contains("width=\"64.0\" height=\"64.0\""), "{svg}");
    // the child is drawn inside the parent group
    let p_at = svg.find("<g id=\"p\">").expect("parent group");
    let q_at = svg.find("<g id=\"q\">").expect("child group");
    assert!(q_at > p_at, "the child group must follow the parent");
    assert!(svg[p_at..].contains("</g>\n</g>"), "the child nests in its parent");
}

#[test]
fn ports_anchor_the_edge_sections() {
    let doc = r#"{"dim":"0.1","notation":"g","graph":{"id":"r","layoutOptions":{"elk.algorithm":"layered","elk.direction":"RIGHT"},"children":[{"id":"a","width":60,"height":40,"ports":[{"id":"out","x":60,"y":20,"side":"EAST"}]},{"id":"b","width":60,"height":40,"ports":[{"id":"in","x":0,"y":20,"side":"WEST"}]}],"edges":[{"id":"ab","sources":["out"],"targets":["in"]}]}}"#;
    let svg = etassia_dim::render(doc).expect("render");
    // a's EAST port to b's WEST port, not the node centers
    assert!(
        svg.contains("<line fill=\"none\" stroke=\"#000000\" stroke-width=\"2.0\" x1=\"60.0\" y1=\"20.0\" x2=\"120.0\" y2=\"20.0\""),
        "{svg}"
    );
}

#[test]
fn orthogonal_edge_routing_draws_the_bends() {
    let doc = r#"{"dim":"0.1","notation":"g","graph":{"id":"r","layoutOptions":{"elk.algorithm":"layered","elk.direction":"RIGHT"},"children":[{"id":"a","width":40,"height":40},{"id":"b","width":40,"height":60}],"edges":[{"id":"ab","sources":["a"],"targets":["b"],"layoutOptions":{"edge.routing":"orthogonal"}}]}}"#;
    let svg = etassia_dim::render(doc).expect("render");
    assert!(svg.contains("<path fill=\"none\" stroke=\"#000000\" stroke-width=\"2.0\" d=\"M "), "{svg}");
    let d = svg
        .split("stroke-width=\"2.0\" d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    // start, two bends at the midpoint, end
    assert_eq!(d.matches(" L ").count(), 3, "{d}");
}

#[test]
fn estimated_size_from_content() {
    let doc = r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"n","content":[{"kind":"label","text":"A very long member line here","role":"member"}]}]}}"#;
    let parsed = etassia_dim::parse(doc).unwrap();
    let (w, h) = etassia_dim::estimated_size(&parsed.graph.children[0]);
    // 28 chars * 7.2 + 24 padding, one line * 18 + 16
    assert_eq!(w, 225.6);
    assert_eq!(h, 34.0);
}

