//! DIM layout coverage: nested children, fixed ports and edge labels are laid
//! out by elkr 0.2.0 layering and render deterministically.

const DOC: &str = r##"{
  "dim": "0.1",
  "notation": "express-g",
  "graph": {
    "id": "root",
    "layoutOptions": { "elk.algorithm": "layered", "elk.direction": "RIGHT" },
    "children": [
      {
        "id": "parent", "width": 200, "height": 120,
        "content": [{ "kind": "label", "text": "Parent", "role": "title" }],
        "ports": [{ "id": "out", "x": 200, "y": 60 }],
        "children": [
          { "id": "child", "width": 80, "height": 40,
            "content": [{ "kind": "label", "text": "Child", "role": "title" }] }
        ]
      },
      {
        "id": "other", "width": 80, "height": 40,
        "content": [{ "kind": "label", "text": "Other", "role": "title" }]
      }
    ],
    "edges": [
      { "id": "e1", "sources": ["parent"], "targets": ["other"],
        "label": { "text": "rel" }, "style": "association" }
    ]
  }
}"##;

#[test]
fn nested_children_ports_and_edge_labels_render_deterministically() {
    let first = etassia_dim::render(DOC).expect("valid DIM document");
    let second = etassia_dim::render(DOC).expect("valid DIM document");
    assert_eq!(first, second);
    assert!(first.starts_with("<svg"));
    assert!(first.contains("Parent"));
    assert!(first.contains("Child"));
    assert!(first.contains("Other"));
    assert!(first.contains("rel"));
}
