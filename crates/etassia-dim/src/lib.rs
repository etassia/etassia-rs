//! Diagram Interchange Model (DIM) 0.1 support.
//!
//! DIM is the boundary between model-holding tools and the engine
//! (specification: `docs/dim/SPEC.md`). A DIM document is an ELK JSON
//! graph extended with node `content` blocks and edge semantic `style`;
//! the pipeline is parse -> layout (elkr) -> render (generic SVG). The
//! output is deterministic: the same document always renders to the same
//! bytes, which is the property the version triple in the specification
//! pins down.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

pub const DIM_VERSION: &str = "0.1";
/// Default deterministic source-size bound for DIM rendering (16 MiB).
pub const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;
/// The layout engine crate and algorithm named in the version triple.
pub const ELKR_VERSION: &str = "0.2.0";
pub const ELKR_ALGORITHM: &str = "layered";

/// The version triple a drawing is reproducible within: the DIM document
/// version, the elkr layout engine version and algorithm, and the renderer
/// runtime version (DIM SPEC §4).
pub fn version_triple(runtime: &str, renderer_version: &str) -> serde_json::Value {
    let layout = serde_json::json!({
        "name": "elkr",
        "version": ELKR_VERSION,
        "algorithm": ELKR_ALGORITHM,
    });
    let renderer = serde_json::json!({
        "name": "etassia",
        "version": renderer_version,
        "runtime": runtime,
    });
    serde_json::json!({
        "document": DIM_VERSION,
        "dim": DIM_VERSION,
        "dim_version": DIM_VERSION,
        "layout_engine": "elkr",
        "layout_engine_name": "elkr",
        "layout_engine_version": ELKR_VERSION,
        "algorithm": ELKR_ALGORITHM,
        "renderer": "etassia",
        "renderer_name": "etassia",
        "renderer_version": renderer_version,
        "runtime": runtime,
        "triple": {
            "document": DIM_VERSION,
            "layout_engine": layout,
            "renderer": renderer,
        },
    })
}

/// The version triple as the compact JSON string reported by the ABI and wasm.
pub fn version_triple_json(runtime: &str, renderer_version: &str) -> String {
    version_triple(runtime, renderer_version).to_string()
}

/// Inject the opt-in `data-etassia-svg-sha256` and
/// `data-etassia-version-triple` attributes into the root `<svg>` element.
/// The hash covers the SVG bytes before the attributes are injected.
pub fn inject_metadata(svg: &str, runtime: &str, renderer_version: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(svg.as_bytes());
    let hash: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let triple = escape_attr(&version_triple_json(runtime, renderer_version));
    let attrs = format!(
        " data-etassia-svg-sha256=\"{hash}\" data-etassia-version-triple=\"{triple}\""
    );
    match svg.find('>') {
        Some(pos) => format!("{}{}{}", &svg[..pos], attrs, &svg[pos..]),
        None => svg.to_string(),
    }
}

fn escape_attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Debug)]
pub enum DimError {
    Json(String),
    Unsupported(String),
    Layout(String),
    Limit(String),
}

impl fmt::Display for DimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DimError::Json(m) => write!(f, "invalid DIM document: {m}"),
            DimError::Unsupported(m) => write!(f, "unsupported DIM feature: {m}"),
            DimError::Layout(m) => write!(f, "layout failed: {m}"),
            DimError::Limit(m) => write!(f, "{m}"),
        }
    }
}

impl DimError {
    /// The C ABI error envelope: `{class,message,line,col}`.
    pub fn to_json(&self) -> String {
        let class = match self {
            DimError::Json(_) => "DimError",
            DimError::Unsupported(_) => "Unsupported",
            DimError::Layout(_) => "LayoutError",
            DimError::Limit(_) => "LimitError",
        };
        let message = self.to_string();
        serde_json::json!({ "class": class, "message": message, "line": 0, "col": 0 }).to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DimDocument {
    pub dim: String,
    pub notation: String,
    pub graph: DimGraph,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DimGraph {
    pub id: String,
    #[serde(default)]
    pub children: Vec<DimNode>,
    #[serde(default)]
    pub edges: Vec<DimEdge>,
    #[serde(default)]
    pub layout_options: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DimNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<ContentBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<DimNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<DimPort>,
}

/// A fixed connection point on a node's boundary (ELK JSON `ports`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DimPort {
    pub id: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default = "default_port_side")]
    pub side: String,
    #[serde(default = "default_port_index")]
    pub index: i64,
}

fn default_port_side() -> String {
    "UNDEFINED".into()
}

fn default_port_index() -> i64 {
    -1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ContentBlock {
    pub kind: String,
    pub text: String,
    #[serde(default = "default_role")]
    pub role: String,
}

fn default_role() -> String {
    "member".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DimEdge {
    pub id: String,
    pub sources: Vec<String>,
    pub targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<EdgeLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layout_options: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EdgeLabel {
    pub text: String,
}

pub fn parse(input: &str) -> Result<DimDocument, DimError> {
    let doc: DimDocument =
        serde_json::from_str(input).map_err(|e| DimError::Json(e.to_string()))?;
    if doc.dim != DIM_VERSION {
        return Err(DimError::Unsupported(format!(
            "DIM version {} is not supported; this engine speaks {DIM_VERSION}",
            doc.dim
        )));
    }
    Ok(doc)
}

/// The node geometry a renderer can assume when the document does not
/// declare it: a deterministic estimate from the content blocks (7.2
/// units per character of the widest line, 18 per line, 24 padding).
pub fn estimated_size(node: &DimNode) -> (f64, f64) {
    if let (Some(w), Some(h)) = (node.width, node.height) {
        return (w, h);
    }
    let lines = node.content.len().max(1);
    let widest = node
        .content
        .iter()
        .map(|b| b.text.chars().count())
        .max()
        .unwrap_or(8) as f64;
    let w = node
        .width
        .unwrap_or_else(|| (widest * 7.2 + 24.0).max(60.0));
    let h = node.height.unwrap_or(lines as f64 * 18.0 + 16.0);
    (w, h)
}

fn dim_node_to_elk(node: &DimNode) -> elkr::ElkNode {
    let (w, h) = estimated_size(node);
    elkr::ElkNode {
        id: node.id.clone(),
        x: None,
        y: None,
        width: Some(w),
        height: Some(h),
        children: node.children.iter().map(dim_node_to_elk).collect(),
        labels: Vec::new(),
        ports: node.ports.iter().map(dim_port_to_elk).collect(),
    }
}

fn dim_port_to_elk(port: &DimPort) -> elkr::elk::ElkPort {
    elkr::elk::ElkPort {
        id: port.id.clone(),
        x: port.x,
        y: port.y,
        width: port.width,
        height: port.height,
        side: port.side.clone(),
        index: port.index,
    }
}

/// The box the renderer draws for an edge label, and the box the elkr
/// label pass places on the route (7.2 units per character, 20 high).
fn edge_label_size(text: &str) -> (f64, f64) {
    (text.chars().count() as f64 * 7.2 + 8.0, 20.0)
}

fn dim_edge_to_elk(e: &DimEdge) -> elkr::ElkEdge {
    let labels = e
        .label
        .iter()
        .map(|label| {
            let (w, h) = edge_label_size(&label.text);
            elkr::elk::ElkLabel {
                text: label.text.clone(),
                x: None,
                y: None,
                width: Some(w),
                height: Some(h),
            }
        })
        .collect();
    elkr::ElkEdge {
        id: e.id.clone(),
        sources: e.sources.clone(),
        targets: e.targets.clone(),
        sections: Vec::new(),
        labels,
        layout_options: elkr::LayoutOptions(e.layout_options.clone()),
    }
}

fn to_elk_graph(doc: &DimDocument) -> elkr::ElkGraph {
    elkr::ElkGraph {
        id: doc.graph.id.clone(),
        children: doc.graph.children.iter().map(dim_node_to_elk).collect(),
        edges: doc.graph.edges.iter().map(dim_edge_to_elk).collect(),
        layout_options: elkr::LayoutOptions(doc.graph.layout_options.clone()),
    }
}

/// Lay the document out and render it to SVG. The returned bytes are a
/// pure function of the document and the (elkr version, renderer)
/// pair.
pub fn render(input: &str) -> Result<String, DimError> {
    let doc = parse(input)?;
    let mut laid = to_elk_graph(&doc);
    elkr::apply(&mut laid).map_err(|e| DimError::Layout(e.to_string()))?;
    render_svg(&doc, &laid)
}

// ---- SVG emission ----

/// Ruby-style float text: one to three decimals, no bare integers.
fn f(v: f64) -> String {
    let s = format!("{v:.3}");
    let t = s.trim_end_matches('0');
    if t.ends_with('.') {
        format!("{t}0")
    } else {
        t.to_string()
    }
}

const STYLES: &[(&str, &str)] = &[
    ("association", "arr-filled"),
    ("reference", "arr-filled"),
    ("generalization", "arr-open-triangle"),
    ("composition", "diamond"),
    ("dependency", "arr-open"),
];

fn marker_ref(style: &str) -> &'static str {
    STYLES
        .iter()
        .find(|(name, _)| *name == style)
        .map(|(_, id)| id)
        .unwrap_or(&"arr-filled")
}

/// The drawing surface: every laid-out node (children are local to their
/// compound parent, so offsets accumulate) and every placed edge label,
/// with a one-unit margin for strokes. Offsets move negative label tops
/// back into the viewBox.
struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    fn new() -> Self {
        Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        }
    }

    fn add(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.min_x = self.min_x.min(x0);
        self.min_y = self.min_y.min(y0);
        self.max_x = self.max_x.max(x1);
        self.max_y = self.max_y.max(y1);
    }

    fn add_nodes(&mut self, nodes: &[elkr::ElkNode], ox: f64, oy: f64) {
        for n in nodes {
            let x = ox + n.x.unwrap_or(0.0);
            let y = oy + n.y.unwrap_or(0.0);
            let w = n.width.unwrap_or(40.0);
            let h = n.height.unwrap_or(40.0);
            self.add(x, y, x + w, y + h);
            self.add_nodes(&n.children, x, y);
        }
    }

    fn add_labels(&mut self, laid: &elkr::ElkGraph) {
        for e in &laid.edges {
            for label in &e.labels {
                let (w, h) = (label.width.unwrap_or(0.0), label.height.unwrap_or(0.0));
                if let (Some(x), Some(y)) = (label.x, label.y) {
                    self.add(x - w / 2.0, y, x + w / 2.0, y + h);
                }
            }
        }
    }
}

/// (offset_x, offset_y, width, height) of the SVG canvas.
fn canvas_bounds(laid: &elkr::ElkGraph) -> (f64, f64, f64, f64) {
    let mut b = Bounds::new();
    b.add_nodes(&laid.children, 0.0, 0.0);
    b.add_labels(laid);
    (b.min_x, b.min_y, b.max_x - b.min_x + 1.0, b.max_y - b.min_y + 1.0)
}

fn render_svg(doc: &DimDocument, laid: &elkr::ElkGraph) -> Result<String, DimError> {
    let (min_x, min_y, width, height) = canvas_bounds(laid);
    let (ox, oy) = (-min_x, -min_y);

    let mut s = String::new();
    s.push_str("<svg\n width=\"");
    s.push_str(&f(width));
    s.push_str("\"\n height=\"");
    s.push_str(&f(height));
    s.push_str("\"\n viewBox=\"0 0 ");
    s.push_str(&f(width));
    s.push(' ');
    s.push_str(&f(height));
    s.push_str("\"\n version=\"1.2\"\n baseProfile=\"tiny\"\n xmlns=\"http://www.w3.org/2000/svg\"\n overflow=\"hidden\"\n role=\"img\"\n>\n");
    push_markers(&mut s, doc);
    render_edges(&mut s, doc, laid, ox, oy)?;
    render_nodes(&mut s, &doc.graph.children, &laid.children, ox, oy)?;
    s.push_str("</svg>");
    Ok(s)
}

fn push_markers(s: &mut String, doc: &DimDocument) {
    // marker vocabulary: one marker per edge style that appears
    let used_styles: BTreeMap<&str, &str> = doc
        .graph
        .edges
        .iter()
        .filter_map(|e| e.style.as_deref().map(|st| (st, marker_ref(st))))
        .collect();
    if used_styles.is_empty() {
        return;
    }
    s.push_str("<defs>\n");
    for (style, id) in &used_styles {
        match *id {
            "arr-open-triangle" | "arr-open" => {
                s.push_str(&format!(
                    "<marker id=\"{id}\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"10\" markerHeight=\"10\" orient=\"auto\"><path fill=\"none\" stroke=\"#000000\" stroke-width=\"1.5\" d=\"M 1 1 L 9 5 L 1 9\"/></marker>\n"
                ));
            }
            "diamond" => {
                s.push_str(&format!(
                    "<marker id=\"{id}\" viewBox=\"0 0 12 8\" refX=\"10\" refY=\"4\" markerWidth=\"12\" markerHeight=\"8\" orient=\"auto\"><path fill=\"#000000\" stroke=\"#000000\" d=\"M 0 4 L 4 0 L 8 4 L 4 8 Z\"/></marker>\n"
                ));
            }
            _ => {
                let _ = style;
                s.push_str(
                    "<marker id=\"arr-filled\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"10\" markerHeight=\"10\" orient=\"auto\"><path fill=\"#000000\" stroke=\"#000000\" d=\"M 1 1 L 9 5 L 1 9 Z\"/></marker>\n",
                );
            }
        }
    }
    s.push_str("</defs>\n");
}

fn render_edges(
    s: &mut String,
    doc: &DimDocument,
    laid: &elkr::ElkGraph,
    ox: f64,
    oy: f64,
) -> Result<(), DimError> {
    for e in &doc.graph.edges {
        let laid_edge = laid
            .edges
            .iter()
            .find(|l| l.id == e.id)
            .ok_or_else(|| DimError::Layout(format!("edge {} was not routed", e.id)))?;
        let section = laid_edge
            .sections
            .first()
            .ok_or_else(|| DimError::Layout(format!("edge {} was not routed", e.id)))?;
        let style = e.style.as_deref().unwrap_or("reference");
        s.push_str(&format!("<g id=\"{}\">\n", e.id));
        push_edge_route(s, section, marker_ref(style), ox, oy);
        if let Some(label) = &e.label {
            push_edge_label(s, label, laid_edge, section, ox, oy);
        }
        s.push_str("</g>\n");
    }
    Ok(())
}

/// A straight section stays a `<line>`; a routed section with bends is a
/// `<path>` through its bend points.
fn push_edge_route(s: &mut String, section: &elkr::EdgeSection, marker: &str, ox: f64, oy: f64) {
    let start = (ox + section.start_point.x, oy + section.start_point.y);
    let end = (ox + section.end_point.x, oy + section.end_point.y);
    if section.bend_points.is_empty() {
        s.push_str(&format!(
            "  <line fill=\"none\" stroke=\"#000000\" stroke-width=\"2.0\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" marker-end=\"url(#{marker})\"/>\n",
            f(start.0),
            f(start.1),
            f(end.0),
            f(end.1),
        ));
        return;
    }
    let mut d = format!("M {} {}", f(start.0), f(start.1));
    for p in &section.bend_points {
        d.push_str(&format!(" L {} {}", f(ox + p.x), f(oy + p.y)));
    }
    d.push_str(&format!(" L {} {}", f(end.0), f(end.1)));
    s.push_str(&format!(
        "  <path fill=\"none\" stroke=\"#000000\" stroke-width=\"2.0\" d=\"{d}\" marker-end=\"url(#{marker})\"/>\n"
    ));
}

/// The elkr label pass places the label box: x is its center, y its top.
fn push_edge_label(
    s: &mut String,
    label: &EdgeLabel,
    laid_edge: &elkr::ElkEdge,
    section: &elkr::EdgeSection,
    ox: f64,
    oy: f64,
) {
    let (tw, th) = edge_label_size(&label.text);
    let placed = laid_edge
        .labels
        .first()
        .and_then(|l| l.x.zip(l.y));
    let (cx, top) = placed.unwrap_or_else(|| {
        let my = (section.start_point.y + section.end_point.y) / 2.0;
        ((section.start_point.x + section.end_point.x) / 2.0, my - th / 2.0)
    });
    s.push_str(&format!(
        "  <rect fill=\"#ffffff\" stroke=\"none\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
        f(ox + cx - tw / 2.0),
        f(oy + top),
        f(tw),
        f(th),
    ));
    s.push_str(&format!(
        "  <text fill=\"#000000\" x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"Arial, Helvetica, sans-serif\" font-size=\"14.0\">{}</text>\n",
        f(ox + cx),
        f(oy + top + th - 5.0),
        xml_escape(&label.text),
    ));
}

fn render_nodes(
    s: &mut String,
    nodes: &[DimNode],
    laid: &[elkr::ElkNode],
    ox: f64,
    oy: f64,
) -> Result<(), DimError> {
    for n in nodes {
        let laid_n = laid
            .iter()
            .find(|l| l.id == n.id)
            .ok_or_else(|| DimError::Layout(format!("node {} missing after layout", n.id)))?;
        let (ew, eh) = estimated_size(n);
        let (w, h) = (
            laid_n.width.unwrap_or(ew),
            laid_n.height.unwrap_or(eh),
        );
        let x = ox + laid_n.x.unwrap_or(0.0);
        let y = oy + laid_n.y.unwrap_or(0.0);
        s.push_str(&format!(
            "<g id=\"{}\">\n  <rect fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"1.0\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
            n.id,
            f(x),
            f(y),
            f(w),
            f(h),
        ));
        let lines = n.content.len().max(1) as f64;
        let line_h = if lines > 1.0 { 18.0 } else { 0.0 };
        let start_y = y + h / 2.0 - (lines - 1.0) * line_h / 2.0;
        for (i, block) in n.content.iter().enumerate() {
            let ty = start_y + i as f64 * line_h + 5.0;
            let weight = if block.role == "title" {
                " font-weight=\"bold\""
            } else {
                ""
            };
            s.push_str(&format!(
                "  <text fill=\"#000000\" x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"Arial, Helvetica, sans-serif\" font-size=\"14.0\"{weight}>{}</text>\n",
                f(x + w / 2.0),
                f(ty),
                xml_escape(&block.text),
            ));
        }
        if !n.children.is_empty() {
            render_nodes(s, &n.children, &laid_n.children, x, y)?;
        }
        s.push_str("</g>\n");
    }
    Ok(())
}

fn xml_escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
