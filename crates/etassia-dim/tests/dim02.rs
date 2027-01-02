//! DIM 0.2 rendering and version-aware validation tests: node and edge
//! formations, positioned labels, links and metadata, shape-aware
//! anchors, self-loops, parallel edges, and the SVG Tiny 1.2 RFC
//! constraints on the emitted SVG.

use std::path::PathBuf;

fn example(name: &str) -> String {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("../../docs/dim/examples");
    path.push(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn golden(name: &str) -> String {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/golden");
    path.push(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn node(id: &str, extra: &str) -> String {
    format!("{{\"id\":\"{id}\",\"width\":60,\"height\":40{extra}}}")
}

fn horizontal_doc(nodes: &str, edges: &str) -> String {
    format!(
        r#"{{"dim":"0.2","notation":"generic","graph":{{"id":"root","layoutOptions":{{"elk.algorithm":"layered","elk.direction":"RIGHT"}},"children":[{nodes}],"edges":[{edges}]}}}}"#
    )
}

fn tag_names(svg: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = svg;
    while let Some(pos) = rest.find('<') {
        rest = &rest[pos + 1..];
        if let Some(stripped) = rest.strip_prefix('/') {
            rest = stripped;
        }
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names
}

fn attr_values<'a>(svg: &'a str, attr: &str) -> Vec<&'a str> {
    // attributes are preceded by a space so `y` never matches `font-family`
    let needle = format!(" {attr}=\"");
    let mut values = Vec::new();
    let mut rest = svg;
    while let Some(pos) = rest.find(&needle) {
        rest = &rest[pos + needle.len()..];
        if let Some(end) = rest.find('"') {
            values.push(&rest[..end]);
            rest = &rest[end + 1..];
        }
    }
    values
}

fn numeric_attr(svg: &str, attr: &str) -> Vec<f64> {
    attr_values(svg, attr)
        .into_iter()
        .map(|v| v.parse::<f64>().unwrap_or_else(|_| panic!("{attr}={v}")))
        .collect()
}

/// Structural SVG Tiny 1.2 / RFC 7996 conformance guards (the
/// `svg_1_2_rfc` claricle profile): allowed elements only, generic font
/// family only, no marker vocabulary, no overflow, no data-* attributes,
/// black and white only.
fn assert_svg_tiny_rfc_conformant(svg: &str) {
    const ALLOWED: &[&str] = &[
        "svg", "title", "desc", "g", "a", "line", "path", "polyline", "polygon", "circle", "rect",
        "ellipse", "text",
    ];
    for tag in tag_names(svg) {
        assert!(
            ALLOWED.contains(&tag.as_str()),
            "disallowed element <{tag}>"
        );
    }
    assert!(!svg.contains("<marker"), "marker element present");
    assert!(!svg.contains("marker-"), "marker property present");
    assert!(!svg.contains("overflow="), "overflow attribute present");
    assert!(!svg.contains("Arial"), "named font family present");
    assert!(!svg.contains("Helvetica"), "named font family present");
    assert!(!svg.contains("data-"), "data-* attribute present");
    for family in attr_values(svg, "font-family") {
        assert_eq!(family, "sans-serif", "font-family must be generic");
    }
    for attr in ["fill", "stroke"] {
        for value in attr_values(svg, attr) {
            assert!(
                matches!(value, "#000000" | "#ffffff" | "none"),
                "disallowed colour {attr}=\"{value}\""
            );
        }
    }
    for value in attr_values(svg, "stroke-width") {
        value
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("stroke-width={value}"));
    }
}

// ---- examples and goldens ----

#[test]
fn express_example_renders_and_matches_its_golden() {
    let input = example("express-as-dim.json");
    let svg = etassia_dim::render(&input).expect("the EXPRESS-G example renders");
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("<title>Complete entity level diagram of example (Page 1 of 2)</title>"));
    assert!(svg.contains("<desc>EXPRESS-G diagram of SCHEMA example"));
    assert_svg_tiny_rfc_conformant(&svg);
    assert_eq!(
        etassia_dim::render(&input).unwrap(),
        svg,
        "not deterministic"
    );
    assert_eq!(svg, golden("express-as-dim.svg"), "golden drifted");
}

#[test]
fn ports_layout_example_renders_and_matches_its_golden() {
    let input = example("ports-layout-as-dim.json");
    let svg = etassia_dim::render(&input).expect("the ports/layout example renders");
    assert!(svg.contains("<title>Ports, nested children and layout options</title>"));
    assert_svg_tiny_rfc_conformant(&svg);
    assert_eq!(svg, golden("ports-layout-as-dim.svg"), "golden drifted");
}

#[test]
fn the_express_example_covers_the_annex_d_formations() {
    let svg = etassia_dim::render(&example("express-as-dim.json")).unwrap();
    // node formations: solid/dashed rects, ellipse, rounded, frame, divider, bars, links
    assert!(
        svg.contains("<ellipse "),
        "subtype constraint ellipse missing"
    );
    assert!(svg.contains(" rx=\""), "rounded box missing");
    assert!(svg.contains("<g id=\"schema-example\">"));
    assert!(svg.contains("<a href=\"1\">"));
    // edge formations: thin/dashed/thick lines, open circle and open arrow glyphs
    assert!(
        svg.contains("stroke-width=\"3.5\""),
        "thick subtype line missing"
    );
    assert!(
        svg.contains("stroke-dasharray=\"5.0 5.0\""),
        "dashed line missing"
    );
    assert!(svg.contains("<circle "), "open-circle glyph missing");
    assert!(svg.contains("<polyline "), "open-arrow glyph missing");
    // labels: role/cardinality/inverse and branch markers
    assert!(svg.contains(">first_name</text>"));
    assert!(svg.contains(">S[1:1]</text>"));
    assert!(svg.contains(">spouses</text>"));
    assert!(svg.contains(">1</text>"));
    // inter-schema reference: rename rendered below the rounded shape
    assert!(svg.contains(">geometry_schema.curve</text>"));
    assert!(svg.contains(">curve AS base_curve</text>"));
}

// ---- node formations ----

#[test]
fn node_shape_stroke_bars_frame_and_divider_render() {
    // dashed outline on a rect (defined type)
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","shape":"rect","stroke":"dashed","width":110,"height":40,
           "content":[{"kind":"label","text":"date","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert_svg_tiny_rfc_conformant(&svg);
    assert!(
        svg.contains(
            "stroke-dasharray=\"5.0 5.0\" x=\"0.0\" y=\"0.0\" width=\"110.0\" height=\"40.0\""
        ),
        "{svg}"
    );
    assert!(svg.contains(">date</text>"));

    // ellipse inscribed in the node box (subtype constraint)
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","shape":"ellipse","width":140,"height":50,
           "content":[{"kind":"label","text":"*sc","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert!(svg.contains("<ellipse "), "{svg}");
    assert!(
        svg.contains("cx=\"70.0\" cy=\"25.0\" rx=\"70.0\" ry=\"25.0\""),
        "{svg}"
    );

    // rounded page reference
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","shape":"rounded","width":90,"height":36,
           "content":[{"kind":"label","text":"2, 4","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert!(
        svg.contains("rx=\"18.0\" ry=\"18.0\" x=\"0.0\" y=\"0.0\" width=\"90.0\" height=\"36.0\""),
        "{svg}"
    );

    // solid frame: the frame is the node box, the rounded shape is inset by
    // 3, the first line sits inside the shape and the rename below it
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","shape":"rounded","frame":"solid","width":200,"height":64,
           "content":[
             {"kind":"label","text":"schema.def","role":"title"},
             {"kind":"label","text":"rename","role":"member"}]}]}}"#,
    )
    .unwrap();
    assert_svg_tiny_rfc_conformant(&svg);
    assert!(svg.contains(
        "<rect fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"1.0\" x=\"0.0\" y=\"0.0\" width=\"200.0\" height=\"64.0\"/>"
    ), "{svg}");
    assert!(
        svg.contains("rx=\"20.0\" ry=\"20.0\" x=\"3.0\" y=\"3.0\" width=\"194.0\" height=\"40.0\""),
        "{svg}"
    );
    assert!(svg.contains(">schema.def</text>"));
    assert!(svg.contains(">rename</text>"));
    let ys = numeric_attr(&svg, "y");
    // schema.def baseline inside the shape (28), rename baseline below it (57)
    assert!(ys.contains(&28.0), "{ys:?}");
    assert!(ys.contains(&57.0), "{ys:?}");

    // dashed frame (inter-schema REFERENCE)
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","shape":"rounded","frame":"dashed","width":200,"height":44,
           "content":[{"kind":"label","text":"ref","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert!(
        svg.contains(
            "stroke-dasharray=\"5.0 5.0\" x=\"0.0\" y=\"0.0\" width=\"200.0\" height=\"44.0\""
        ),
        "{svg}"
    );
    assert!(
        svg.contains("rx=\"19.0\" ry=\"19.0\" x=\"3.0\" y=\"3.0\" width=\"194.0\" height=\"38.0\""),
        "{svg}"
    );

    // bars: one inner rule inset a tenth of the width, forming the
    // double rule with the shape outline (simple type)
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","bars":"right","width":100,"height":36,
           "content":[{"kind":"label","text":"STRING","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert_eq!(svg.matches("<line ").count(), 1, "{svg}");
    let xs = numeric_attr(&svg, "x1");
    assert_eq!(xs, vec![90.0], "{xs:?}");
    assert!(numeric_attr(&svg, "y1").iter().all(|&y| y == 0.0));
    assert!(numeric_attr(&svg, "y2").iter().all(|&y| y == 36.0));

    // bars left with a dashed outline (SELECT): the inner rule is dashed too
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","bars":"left","stroke":"dashed","width":110,"height":36,
           "content":[{"kind":"label","text":"choice","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert_eq!(svg.matches("<line ").count(), 1, "{svg}");
    let xs = numeric_attr(&svg, "x1");
    assert_eq!(xs, vec![11.0], "{xs:?}");
    assert!(
        svg.contains("stroke-width=\"1.0\" stroke-dasharray=\"5.0 5.0\" x1=\"11.0\""),
        "{svg}"
    );
    assert!(
        svg.contains(
            "stroke-dasharray=\"5.0 5.0\" x=\"0.0\" y=\"0.0\" width=\"110.0\" height=\"36.0\""
        ),
        "{svg}"
    );

    // divider: one horizontal rule at half height, the title in the upper band
    let svg = etassia_dim::render(
        r#"{"dim":"0.2","notation":"express-g","graph":{"id":"r","children":[
          {"id":"n","divider":true,"width":140,"height":56,
           "content":[{"kind":"label","text":"example","role":"title"}]}]}}"#,
    )
    .unwrap();
    assert_eq!(svg.matches("<line ").count(), 1, "{svg}");
    assert!(
        svg.contains("x1=\"0.0\" y1=\"28.0\" x2=\"140.0\" y2=\"28.0\""),
        "{svg}"
    );
    assert!(svg.contains(">example</text>"));
    assert!(numeric_attr(&svg, "y").contains(&19.0), "{svg}");
}

#[test]
fn divider_lower_band_stacks_following_lines() {
    let doc = r#"{"dim":"0.2","notation":"g","graph":{"id":"r",
      "children":[{"id":"s","divider":true,"width":140,"height":80,
        "content":[
          {"kind":"label","text":"header","role":"title"},
          {"kind":"label","text":"one","role":"member"},
          {"kind":"label","text":"two","role":"member"}
        ]}]}}"#;
    let svg = etassia_dim::render(doc).unwrap();
    let group = svg
        .split("<g id=\"s\">")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    // divider at 40; header in the upper band (baseline 25); the two lower
    // lines centred on the lower band midpoint 60 (line centres 51 and 69):
    // baselines 56 and 74. The leading 0.0 is the node rect's y.
    assert!(group.contains("y1=\"40.0\""));
    let ys = numeric_attr(group, "y");
    assert_eq!(ys, vec![0.0, 25.0, 56.0, 74.0], "{ys:?}");
}

// ---- edge formations ----

#[test]
fn edge_lines_ends_and_style_precedence_render_as_primitives() {
    let edges = r#"
      { "id": "solid", "sources": ["a"], "targets": ["b"], "line": "solid",
        "ends": { "target": "open-circle" } },
      { "id": "dashed", "sources": ["a"], "targets": ["c"], "line": "dashed",
        "ends": { "target": "open-arrow" } },
      { "id": "thick", "sources": ["a"], "targets": ["d"], "line": "thick",
        "ends": { "source": "open-circle", "target": "open-arrow" } },
      { "id": "uml", "sources": ["a"], "targets": ["e"], "style": "generalization" },
      { "id": "superseded", "sources": ["a"], "targets": ["f"],
        "style": "composition", "ends": {} }
    "#;
    let nodes = [
        node("a", ""),
        node("b", ""),
        node("c", ""),
        node("d", ""),
        node("e", ""),
        node("f", ""),
    ]
    .join(",");
    let doc = horizontal_doc(&nodes, edges);
    let svg = etassia_dim::render(&doc).unwrap();
    assert_svg_tiny_rfc_conformant(&svg);

    let group = |id: &str| -> String {
        svg.split(&format!("<g id=\"{id}\">"))
            .nth(1)
            .unwrap()
            .split("</g>")
            .next()
            .unwrap()
            .to_string()
    };
    // solid: normal width, open circle at the target
    let solid = group("solid");
    assert!(solid.contains("stroke-width=\"2.0\""));
    assert!(solid.contains("<circle "), "{solid}");
    assert!(!solid.contains("stroke-dasharray"));
    // dashed: dash pattern plus an open arrow polyline
    let dashed = group("dashed");
    assert!(dashed.contains("stroke-dasharray=\"5.0 5.0\""));
    assert!(dashed.contains("<polyline "), "{dashed}");
    // thick: heavier stroke, glyphs at both ends
    let thick = group("thick");
    assert!(thick.contains("stroke-width=\"3.5\""));
    assert_eq!(thick.matches("<circle ").count(), 1, "{thick}");
    assert_eq!(thick.matches("<polyline ").count(), 1, "{thick}");
    // a 0.1 style still draws its glyph, as a primitive polygon
    let uml = group("uml");
    assert!(uml.contains("<polygon "), "{uml}");
    assert!(!uml.contains("<polyline"));
    // an explicit ends object supersedes the style-derived glyph
    let superseded = group("superseded");
    assert!(!superseded.contains("<polygon"), "{superseded}");
    assert!(!superseded.contains("<circle"), "{superseded}");
    assert!(!superseded.contains("<polyline"), "{superseded}");
}

// ---- labels ----

#[test]
fn positioned_labels_place_source_target_fraction_and_side() {
    let edges = r#"{
      "id": "ab", "sources": ["a"], "targets": ["b"],
      "labels": [
        { "text": "role S[0:1]", "placement": "source", "side": "above", "width": 80, "height": 18 },
        { "text": "(INV)", "placement": "source", "side": "below", "width": 50, "height": 18 },
        { "text": "to_b", "placement": "target", "side": "above", "width": 40, "height": 18 },
        { "text": "q", "placement": 0.25, "side": "below", "width": 20, "height": 18 }
      ]
    }"#;
    let doc = horizontal_doc(&format!("{},{}", node("a", ""), node("b", "")), edges);
    let svg = etassia_dim::render(&doc).unwrap();
    assert_svg_tiny_rfc_conformant(&svg);
    let group = svg
        .split("<g id=\"ab-labels\">")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    let text_pos = |text: &str| -> (f64, f64) {
        let chunk = group
            .split(">")
            .find(|chunk| chunk.starts_with(text))
            .unwrap_or_else(|| panic!("label {text} missing: {group}"));
        // chunk looks like `role S[0:1]</text>\n` — the position is on the
        // `<text ...>` element before it
        let at = group.find(chunk).unwrap();
        let before = &group[..at];
        let element = before.rsplit("<text ").next().unwrap();
        (
            attr_values(element, "x")[0].parse().unwrap(),
            attr_values(element, "y")[0].parse().unwrap(),
        )
    };
    // route runs (60,42) -> (120,42) after the canvas shifted down 22 to
    // make room for the source/above label above the node boxes (y 22..62).
    // source/above: offset 0, half width 40 clamped to L/2 = 30, center x 90;
    //   the preferred box (y 24..42) crosses the node boxes, so the label
    //   moves above them to top 0, baseline 13
    assert_eq!(text_pos("role S[0:1]"), (90.0, 13.0));
    // source/below: half width 25, center x 85, top 42, baseline 55
    assert_eq!(text_pos("(INV)"), (85.0, 55.0));
    // target/above: half width 20 back from 120, center x 100, top 24,
    //   baseline 37 (the box ends between the two nodes, clear of both)
    assert_eq!(text_pos("to_b"), (100.0, 37.0));
    // fraction 0.25: below collides with (INV) and the other sides hit the
    //   nodes or to_b, so the label stacks outward below (INV): top 66,
    //   baseline 79, still centered on the 0.25 anchor x 75
    assert_eq!(text_pos("q"), (75.0, 79.0));
    // no two labels overlap and none sits inside a node box
    assert!(group.contains("x=\"50.0\" y=\"0.0\" width=\"80.0\" height=\"18.0\""));
    assert!(group.contains("x=\"60.0\" y=\"42.0\" width=\"50.0\" height=\"18.0\""));
    assert!(group.contains("x=\"80.0\" y=\"24.0\" width=\"40.0\" height=\"18.0\""));
    assert!(group.contains("x=\"65.0\" y=\"66.0\" width=\"20.0\" height=\"18.0\""));
}

#[test]
fn dim_0_2_label_defaults_are_middle_above_offset_zero() {
    let edges = r#"{"id":"ab","sources":["a"],"targets":["b"],
      "labels":[{"text":"bare"}]}"#;
    let doc = horizontal_doc(&format!("{},{}", node("a", ""), node("b", "")), edges);
    let svg = etassia_dim::render(&doc).unwrap();
    // measured size: 4 chars * 7.2 + 8 = 36.8 wide, 20 high; middle above:
    // center x 90, top 20 - 20 = 0, baseline 15
    assert!(
        svg.contains("x=\"71.6\" y=\"0.0\" width=\"36.8\" height=\"20.0\""),
        "{svg}"
    );
    assert!(svg.contains(">bare</text>"));
    assert!(svg.contains("x=\"90.0\" y=\"15.0\""), "{svg}");
}

#[test]
fn a_dim_0_1_label_in_a_0_2_document_keeps_center_placement() {
    let edges = r#"{"id":"ab","sources":["a"],"targets":["b"],"label":{"text":"old"}}"#;
    let doc = horizontal_doc(&format!("{},{}", node("a", ""), node("b", "")), edges);
    let svg = etassia_dim::render(&doc).unwrap();
    // elkrb CENTER placement: midpoint x 90, top = start.y - h - 5 = 20 - 20 - 5 = -5;
    // the canvas shifts the negative top back into view (oy = 5)
    assert!(
        svg.contains("x=\"75.2\" y=\"0.0\" width=\"29.6\" height=\"20.0\""),
        "{svg}"
    );
    assert!(svg.contains("x=\"90.0\" y=\"15.0\""), "{svg}");
    // the route y is shifted by the same 5-unit origin offset (20 -> 25)
    assert!(
        svg.contains("x1=\"60.0\" y1=\"25.0\" x2=\"120.0\" y2=\"25.0\""),
        "{svg}"
    );
}

// ---- links and metadata ----

#[test]
fn links_wrap_node_and_edge_ink_and_metadata_becomes_title_desc() {
    let doc = r#"{
      "dim": "0.2", "notation": "express-g",
      "title": "Page title",
      "description": "Page description",
      "graph": { "id": "root", "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "RIGHT" },
        "children": [
          { "id": "a", "width": 60, "height": 40, "link": { "href": "1", "title": "Entity" },
            "content": [{ "kind": "label", "text": "person", "role": "title" }] },
          { "id": "b", "width": 60, "height": 40,
            "content": [{ "kind": "label", "text": "STRING", "role": "title" }] }
        ],
        "edges": [
          { "id": "e", "sources": ["a"], "targets": ["b"],
            "link": { "href": "https://example.org/e", "target": "_blank" },
            "labels": [{ "text": "name", "placement": "middle", "side": "above" }] }
        ] } }"#;
    let svg = etassia_dim::render(doc).unwrap();
    assert_svg_tiny_rfc_conformant(&svg);
    assert!(svg.contains("<title>Page title</title>\n<desc>Page description</desc>"));
    let title_at = svg.find("<title>Page title</title>").unwrap();
    let first_ink = svg.find("<g id=").unwrap();
    assert!(title_at < first_ink, "title must precede the ink");
    // node link wraps the node ink (shape + content) and carries its title
    let a_group = svg
        .split("<g id=\"a\">\n")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    assert!(
        a_group.starts_with("<a href=\"1\">\n<title>Entity</title>\n"),
        "{a_group}"
    );
    assert!(a_group.contains("<rect "));
    assert!(a_group.contains(">person</text>"));
    assert!(a_group.trim_end().ends_with("</a>"));
    // edge link wraps route, glyphs and labels
    let e_group = svg
        .split("<g id=\"e\">\n")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    assert!(
        e_group.starts_with("<a href=\"https://example.org/e\" target=\"_blank\">\n"),
        "{e_group}"
    );
    assert!(e_group.contains("<line "));
    assert!(e_group.trim_end().ends_with("</a>"));
    // labels paint last in their own group, wrapped by the same link
    let e_labels = svg
        .split("<g id=\"e-labels\">\n")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    assert!(
        e_labels.starts_with("<a href=\"https://example.org/e\" target=\"_blank\">\n"),
        "{e_labels}"
    );
    assert!(e_labels.contains(">name</text>"));
    assert!(e_labels.trim_end().ends_with("</a>"));
    let e_labels_at = svg.find("<g id=\"e-labels\">").unwrap();
    let node_at = svg.find("<g id=\"a\">").unwrap();
    assert!(node_at < e_labels_at, "labels must paint above the nodes");
}

#[test]
fn a_document_without_metadata_emits_no_title_or_desc() {
    let doc = horizontal_doc(&node("a", ""), "");
    let svg = etassia_dim::render(&doc).unwrap();
    assert!(!svg.contains("<title>"));
    assert!(!svg.contains("<desc>"));
    assert!(svg.contains("role=\"img\""));
}

// ---- shape-aware anchors, self-loops, parallel edges ----

#[test]
fn ellipse_and_rounded_endpoints_attach_on_the_drawn_shape() {
    // an ellipse with a parallel pair: the offsets land on the ellipse
    let doc = r#"{
      "dim": "0.2", "notation": "g",
      "graph": { "id": "r", "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "RIGHT" },
        "children": [
          { "id": "a", "shape": "ellipse", "width": 120, "height": 40 },
          { "id": "b", "shape": "ellipse", "width": 120, "height": 40 }
        ],
        "edges": [
          { "id": "e1", "sources": ["a"], "targets": ["b"] },
          { "id": "e2", "sources": ["a"], "targets": ["b"] }
        ] } }"#;
    let svg = etassia_dim::render(doc).unwrap();
    // a sits at x 0..120, y 0..40 (centre 60,20, radii 60,20); b at 180..300
    let xs = numeric_attr(&svg, "x1");
    let ys = numeric_attr(&svg, "y1");
    let x2s = numeric_attr(&svg, "x2");
    let y2s = numeric_attr(&svg, "y2");
    assert_eq!(xs.len(), 2, "{svg}");
    for i in 0..2 {
        let dx = (xs[i] - 60.0) / 60.0;
        let dy = (ys[i] - 20.0) / 20.0;
        // rendered coordinates are rounded to three decimals
        assert!(
            (dx * dx + dy * dy - 1.0).abs() < 1e-3,
            "start off ellipse: {} {}",
            xs[i],
            ys[i]
        );
        let dx = (x2s[i] - 240.0) / 60.0;
        let dy = (y2s[i] - 20.0) / 20.0;
        assert!(
            (dx * dx + dy * dy - 1.0).abs() < 1e-3,
            "end off ellipse: {} {}",
            x2s[i],
            y2s[i]
        );
    }
    // the parallel offsets separate the two routes by 8 along the side
    assert!(
        (ys[0] - ys[1]).abs() > 1.0,
        "parallel edges overlap: {ys:?}"
    );
}

#[test]
fn parallel_edges_get_distinct_routes() {
    let edges = r#"
      { "id": "e1", "sources": ["a"], "targets": ["b"] },
      { "id": "e2", "sources": ["a"], "targets": ["b"] }
    "#;
    let doc = horizontal_doc(&format!("{},{}", node("a", ""), node("b", "")), edges);
    let svg = etassia_dim::render(&doc).unwrap();
    // a at 0..60, b at 120..180; the two 8 apart, centred on y 20
    assert!(
        svg.contains("x1=\"60.0\" y1=\"16.0\" x2=\"120.0\" y2=\"16.0\""),
        "{svg}"
    );
    assert!(
        svg.contains("x1=\"60.0\" y1=\"24.0\" x2=\"120.0\" y2=\"24.0\""),
        "{svg}"
    );

    // with labels on both, the routes stay distinct and the labels render
    let edges = r#"
      { "id": "e1", "sources": ["a"], "targets": ["b"], "labels": [{ "text": "one", "placement": "source", "side": "above" }] },
      { "id": "e2", "sources": ["a"], "targets": ["b"], "labels": [{ "text": "two", "placement": "source", "side": "below" }] }
    "#;
    let doc = horizontal_doc(&format!("{},{}", node("a", ""), node("b", "")), edges);
    let svg = etassia_dim::render(&doc).unwrap();
    assert!(svg.contains(">one</text>"));
    assert!(svg.contains(">two</text>"));
    let xs1 = numeric_attr(&svg, "y1");
    assert!(xs1.len() == 2 && (xs1[0] - xs1[1]).abs() == 8.0, "{xs1:?}");
}

#[test]
fn parallel_routes_between_layers_take_distinct_channels() {
    let doc = r#"{
      "dim": "0.2", "notation": "express-g",
      "graph": { "id": "root", "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "RIGHT" },
        "children": [
          { "id": "a", "width": 60, "height": 120,
            "content": [{ "kind": "label", "text": "a", "role": "title" }] },
          { "id": "b", "width": 60, "height": 40 },
          { "id": "c", "width": 60, "height": 40 },
          { "id": "d", "width": 60, "height": 40 }
        ],
        "edges": [
          { "id": "ab", "sources": ["a"], "targets": ["b"], "layoutOptions": { "edge.routing": "orthogonal" } },
          { "id": "ac", "sources": ["a"], "targets": ["c"], "layoutOptions": { "edge.routing": "orthogonal" } },
          { "id": "ad", "sources": ["a"], "targets": ["d"], "layoutOptions": { "edge.routing": "orthogonal" } }
        ] } }"#;
    let svg = etassia_dim::render(doc).unwrap();
    let mut channels = Vec::new();
    for d in attr_values(&svg, "d") {
        let parts: Vec<&str> = d.split(" L ").collect();
        if parts.len() == 4 {
            let x = parts[1].split_whitespace().next().unwrap();
            channels.push(x.to_string());
        }
    }
    assert_eq!(channels.len(), 3, "{svg}");
    let unique: std::collections::BTreeSet<_> = channels.iter().collect();
    assert_eq!(unique.len(), 3, "routes share a channel: {channels:?}");
}

#[test]
fn self_loop_edges_route_and_render() {
    let doc = r#"{
      "dim": "0.2", "notation": "express-g",
      "graph": { "id": "r", "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "DOWN" },
        "children": [
          { "id": "person", "shape": "rect", "width": 120, "height": 40,
            "content": [{ "kind": "label", "text": "person", "role": "title" }] }
        ],
        "edges": [
          { "id": "self-children", "sources": ["person"], "targets": ["person"],
            "line": "solid", "ends": { "target": "open-circle" },
            "labels": [
              { "text": "children S[0:?]", "placement": "source", "side": "right", "width": 100, "height": 18 },
              { "text": "(INV) parents S[0:?]", "placement": "source", "side": "right", "width": 120, "height": 18 }
            ] }
        ] } }"#;
    let svg = etassia_dim::render(doc).expect("self-loop must route");
    assert_svg_tiny_rfc_conformant(&svg);
    // the loop leaves (120,10), bends out 24 to x 144 and re-enters at (120,30)
    assert!(
        svg.contains("d=\"M 120.0 10.0 L 144.0 10.0 L 144.0 30.0 L 120.0 30.0\""),
        "{svg}"
    );
    assert!(
        svg.contains("<circle "),
        "open-circle glyph at the loop end missing"
    );
    assert!(svg.contains(">children S[0:?]</text>"));
    assert!(svg.contains(">(INV) parents S[0:?]</text>"));
    // the two source/right labels stack outward without overlapping:
    // boxes [144, 244] and [246, 366] at top 11
    assert!(
        svg.contains("x=\"144.0\" y=\"11.0\" width=\"100.0\" height=\"18.0\""),
        "{svg}"
    );
    assert!(
        svg.contains("x=\"246.0\" y=\"11.0\" width=\"120.0\" height=\"18.0\""),
        "{svg}"
    );
}

// ---- graph-level validation ----

#[test]
fn dim_0_1_documents_reject_the_0_2_vocabulary() {
    let cases = [
        (
            "title",
            r#"{"dim":"0.1","notation":"g","title":"x","graph":{"id":"r"}}"#,
        ),
        (
            "description",
            r#"{"dim":"0.1","notation":"g","description":"x","graph":{"id":"r"}}"#,
        ),
        (
            "shape",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","shape":"rect"}]}}"#,
        ),
        (
            "stroke",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","stroke":"dashed"}]}}"#,
        ),
        (
            "bars",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","bars":"left"}]}}"#,
        ),
        (
            "frame",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","frame":"solid"}]}}"#,
        ),
        (
            "divider",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","divider":true}]}}"#,
        ),
        (
            "link",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","link":{"href":"1"}}]}}"#,
        ),
        (
            "line",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"line":"dashed"}]}}"#,
        ),
        (
            "ends",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"ends":{"target":"open-circle"}}]}}"#,
        ),
        (
            "labels",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x"}]}]}}"#,
        ),
        (
            "edge link",
            r#"{"dim":"0.1","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"link":{"href":"1"}}]}}"#,
        ),
    ];
    for (name, doc) in cases {
        let err = etassia_dim::parse(doc).expect_err("0.2 vocabulary must be rejected in 0.1");
        let message = err.to_string();
        assert!(message.contains("unknown field"), "{name}: {message}");
        assert!(message.contains("DIM 0.1"), "{name}: {message}");
    }
}

#[test]
fn dim_0_2_documents_reject_unknown_fields() {
    let cases = [
        (
            "document",
            r#"{"dim":"0.2","notation":"g","unexpected":1,"graph":{"id":"r"}}"#,
            "unexpected",
        ),
        (
            "node",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","shade":"x"}]}}"#,
            "shade",
        ),
        (
            "content",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","content":[{"kind":"label","text":"x","weight":"bold"}]}]}}"#,
            "weight",
        ),
        (
            "port",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","ports":[{"id":"p","angle":1}]}]}}"#,
            "angle",
        ),
        (
            "node link",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","link":{"href":"1","rel":"x"}}]}}"#,
            "rel",
        ),
        (
            "edge",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"weight":2}]}}"#,
            "weight",
        ),
        (
            "ends",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"ends":{"middle":"none"}}]}}"#,
            "middle",
        ),
        (
            "label",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x","align":"center"}]}]}}"#,
            "align",
        ),
        (
            "edge link",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"link":{"href":"1","download":true}}]}}"#,
            "download",
        ),
        (
            "graph",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","direction":"DOWN"}}"#,
            "direction",
        ),
    ];
    for (name, doc, field) in cases {
        let err = etassia_dim::parse(doc).expect_err("unknown field must be rejected");
        let message = err.to_string();
        assert!(message.contains(field), "{name}: {message}");
        assert!(message.contains("unknown field"), "{name}: {message}");
    }
}

#[test]
fn dim_0_2_validates_enum_values_and_ranges() {
    let cases = [
        (
            "shape",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","shape":"hexagon"}]}}"#,
        ),
        (
            "stroke",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","stroke":"dotted"}]}}"#,
        ),
        (
            "bars",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","bars":"both"}]}}"#,
        ),
        (
            "frame",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","frame":"double"}]}}"#,
        ),
        (
            "line",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"line":"wavy"}]}}"#,
        ),
        (
            "ends",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"ends":{"target":"diamond"}}]}}"#,
        ),
        (
            "side",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x","side":"top"}]}]}}"#,
        ),
        (
            "placement name",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x","placement":"center"}]}]}}"#,
        ),
        (
            "placement range",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x","placement":1.5}]}]}}"#,
        ),
        (
            "label text",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":""}]}]}}"#,
        ),
        (
            "label width",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["a"],"targets":["b"],"labels":[{"text":"x","width":-1}]}]}}"#,
        ),
        (
            "content kind",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","content":[{"kind":"header","text":"x"}]}]}}"#,
        ),
        (
            "content role",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","content":[{"kind":"label","text":"x","role":"caption"}]}]}}"#,
        ),
        (
            "link href",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","link":{"href":""}}]}}"#,
        ),
        (
            "empty sources",
            r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":[],"targets":["b"]}]}}"#,
        ),
    ];
    for (name, doc) in cases {
        let err = etassia_dim::parse(doc)
            .err()
            .unwrap_or_else(|| panic!("{name} must be rejected"));
        assert!(!err.to_string().is_empty(), "{name} should carry a message");
    }
}

#[test]
fn unsupported_versions_are_rejected_before_field_validation() {
    for version in ["0.3", "1.0", "2"] {
        let doc =
            format!(r#"{{"dim":"{version}","notation":"g","graph":{{"id":"r","bogus":true}}}}"#);
        let err = etassia_dim::parse(&doc).expect_err("unknown version must fail");
        let message = err.to_string();
        assert!(message.contains(version), "{message}");
        assert!(message.contains("not supported"), "{message}");
    }
    // a non-string dim is also an unsupported version, not a schema error
    let err = etassia_dim::parse(r#"{"dim":0.2,"notation":"g","graph":{"id":"r"}}"#)
        .expect_err("numeric dim must fail");
    assert!(err.to_string().contains("not supported"));
    // a missing dim is a plain JSON error
    let err = etassia_dim::parse(r#"{"notation":"g","graph":{"id":"r"}}"#)
        .expect_err("missing dim must fail");
    assert!(err.to_string().contains("missing field `dim`"));
}

#[test]
fn dim_0_2_accepts_the_0_1_vocabulary_and_node_layout_options() {
    // 0.1 members remain valid in 0.2, including the node layoutOptions
    // drift fix from the 0.2 schema (node01/node02 both carry it)
    let doc = r#"{
      "dim": "0.2", "notation": "uml-class",
      "graph": { "id": "r", "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "RIGHT" },
        "children": [
          { "id": "a", "width": 120, "height": 60,
            "layoutOptions": { "elk.portConstraints": "FIXED_ORDER" },
            "ports": [{ "id": "out", "x": 120, "y": 30, "side": "EAST" }],
            "content": [{ "kind": "label", "text": "A", "role": "title" }] },
          { "id": "b", "width": 120, "height": 60,
            "content": [{ "kind": "label", "text": "B", "role": "title" }] }
        ],
        "edges": [
          { "id": "ab", "sources": ["out"], "targets": ["b"],
            "style": "association", "label": { "text": "lives at" },
            "layoutOptions": { "edge.routing": "orthogonal" } }
        ] } }"#;
    let parsed = etassia_dim::parse(doc).expect("0.2 accepts the 0.1 vocabulary");
    assert_eq!(parsed.dim, "0.2");
    assert_eq!(
        parsed.graph.children[0]
            .layout_options
            .get("elk.portConstraints")
            .map(String::as_str),
        Some("FIXED_ORDER")
    );
    let svg = etassia_dim::render(doc).expect("renders");
    assert_svg_tiny_rfc_conformant(&svg);
    assert!(svg.contains(">lives at</text>"));

    // a 0.1 document may carry node layoutOptions too (the node01 drift fix)
    let doc01 = r#"{"dim":"0.1","notation":"g","graph":{"id":"r","children":[{"id":"a","layoutOptions":{"elk.padding":"[top=5]"}}]}}"#;
    let parsed = etassia_dim::parse(doc01).expect("0.1 accepts node layoutOptions");
    assert_eq!(parsed.dim, "0.1");
}

#[test]
fn dim_0_2_round_trips_through_serde() {
    let input = example("express-as-dim.json");
    let doc = etassia_dim::parse(&input).unwrap();
    let text = serde_json::to_string(&doc).unwrap();
    let again = etassia_dim::parse(&text).unwrap();
    assert_eq!(doc, again, "serialized DIM 0.2 must round-trip");

    let direct: etassia_dim::DimDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(direct, doc);
    // the manual Deserialize enforces the same version rules
    assert!(serde_json::from_str::<etassia_dim::DimDocument>(
        r#"{"dim":"0.1","notation":"g","graph":{"id":"r"},"title":"x"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<etassia_dim::DimDocument>(
        r#"{"dim":"9.9","notation":"g","graph":{"id":"r"}}"#
    )
    .is_err());
}

#[test]
fn dim_0_2_fuzz_smoke_never_panics() {
    let bodies = [
        r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","shape":"ellipse","bars":"left","frame":"dashed","divider":true,"link":{"href":"1"}}],"edges":[{"id":"e","sources":["a"],"targets":["a"],"line":"thick","ends":{"source":"open-circle","target":"open-arrow"},"labels":[{"text":"x","placement":0.5,"side":"left","offset":3.0,"width":10,"height":10},{"text":null}]}]}}"#,
        r#"{"dim":"0.2","notation":"g","graph":{"id":"r","children":[{"id":"a","width":-5,"height":0,"shape":"rounded"}]}}"#,
        r#"{"dim":"0.2","notation":"g","graph":{"id":"r","edges":[{"id":"e","sources":["ghost"],"targets":["ghost2"],"ends":{"target":"open-circle"}}]}}"#,
    ];
    for body in bodies {
        let _ = etassia_dim::render(body);
    }
}

fn svg_size(svg: &str) -> (f64, f64) {
    let header_end = svg.find('>').unwrap_or(svg.len());
    let header = &svg[..header_end];
    let width = attr_values(header, "width")[0].parse::<f64>().unwrap();
    let height = attr_values(header, "height")[0].parse::<f64>().unwrap();
    (width, height)
}

fn group_body<'a>(svg: &'a str, id: &str) -> Option<&'a str> {
    let needle = format!("<g id=\"{id}\">");
    let start = svg.find(&needle)? + needle.len();
    let rest = &svg[start..];
    let end = rest.find("</g>")?;
    Some(&rest[..end])
}

fn first_rect(body: &str) -> Option<(f64, f64, f64, f64)> {
    let start = body.find("<rect")?;
    let rest = &body[start..];
    let end = rest.find("/>").or_else(|| rest.find('>'))?;
    let tag = &rest[..end];
    let values = ["x", "y", "width", "height"].map(|name| {
        attr_values(tag, name)
            .first()
            .and_then(|v| v.parse::<f64>().ok())
    });
    Some((values[0]?, values[1]?, values[2]?, values[3]?))
}

fn path_points(d: &str) -> Vec<(f64, f64)> {
    let numbers: Vec<f64> = d
        .split_whitespace()
        .filter_map(|token| token.parse::<f64>().ok())
        .collect();
    numbers
        .chunks_exact(2)
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

fn segment_crosses_rect(a: (f64, f64), b: (f64, f64), rect: (f64, f64, f64, f64)) -> bool {
    let (x, y, w, h) = rect;
    let eps = 1.5;
    let (x0, x1, y0, y1) = (x + eps, x + w - eps, y + eps, y + h - eps);
    if (a.0 - b.0).abs() < 1e-6 {
        x0 < a.0 && a.0 < x1 && a.1.max(b.1) > y0 && a.1.min(b.1) < y1
    } else if (a.1 - b.1).abs() < 1e-6 {
        y0 < a.1 && a.1 < y1 && a.0.max(b.0) > x0 && a.0.min(b.0) < x1
    } else {
        false
    }
}

fn chain_document(count: usize, options: &str) -> String {
    let nodes: Vec<String> = (0..count).map(|i| node(&format!("n{i}"), "")).collect();
    let edges: Vec<String> = (0..count - 1)
        .map(|i| {
            format!(
                "{{\"id\":\"e{i}\",\"sources\":[\"n{i}\"],\"targets\":[\"n{}\"],\"layoutOptions\":{{\"edge.routing\":\"orthogonal\"}}}}",
                i + 1
            )
        })
        .collect();
    format!(
        r#"{{"dim":"0.2","notation":"express-g","graph":{{"id":"root","layoutOptions":{{"elk.algorithm":"layered","elk.direction":"RIGHT"{options}}},"children":[{}],"edges":[{}]}}}}"#,
        nodes.join(","),
        edges.join(",")
    )
}

#[test]
fn a_wide_layer_chain_wraps_into_stacked_bands() {
    let doc = chain_document(12, "");
    let svg = etassia_dim::render(&doc).unwrap();
    assert_svg_tiny_rfc_conformant(&svg);
    let (width, height) = svg_size(&svg);
    // Unwrapped this chain would be 12 * 60 + 11 * 60 = 1380 wide and 40
    // high; the wrap brings it to a near-page proportion.
    assert!(width < 800.0, "wrapped width {width}");
    assert!(height > 150.0, "wrapped height {height}");
    let aspect = width / height;
    assert!(
        (0.5..3.5).contains(&aspect),
        "wrapped aspect {aspect} ({width}x{height})"
    );
    // Deterministic: the same document renders the same bytes.
    assert_eq!(svg, etassia_dim::render(&doc).unwrap());
}

#[test]
fn wrapped_routes_do_not_cross_node_interiors() {
    let doc = chain_document(12, "");
    let svg = etassia_dim::render(&doc).unwrap();
    let node_boxes: Vec<(String, (f64, f64, f64, f64))> = (0..12)
        .filter_map(|i| {
            let id = format!("n{i}");
            let body = group_body(&svg, &id)?;
            Some((id, first_rect(body)?))
        })
        .collect();
    assert_eq!(node_boxes.len(), 12, "every node is drawn");
    let mut paths = 0;
    for i in 0..11 {
        let edge_id = format!("e{i}");
        let body = group_body(&svg, &edge_id).expect("edge group");
        let start = body.find("d=\"").expect("path data") + 3;
        let rest = &body[start..];
        let end = rest.find('"').unwrap();
        let points = path_points(&rest[..end]);
        assert!(points.len() >= 2, "edge {edge_id} has a route");
        paths += 1;
        for pair in points.windows(2) {
            for (node_id, rect) in &node_boxes {
                assert!(
                    !segment_crosses_rect(pair[0], pair[1], *rect),
                    "edge {edge_id} crosses node {node_id}"
                );
            }
        }
    }
    assert_eq!(paths, 11);
}

#[test]
fn wrapping_strategy_off_keeps_a_wide_chain_on_one_row() {
    let doc = chain_document(12, r#","elk.layered.wrapping.strategy":"OFF""#);
    let svg = etassia_dim::render(&doc).unwrap();
    let (width, height) = svg_size(&svg);
    assert!(width > 1000.0, "unwrapped width {width}");
    assert!(height < 100.0, "unwrapped height {height}");
}
