//! Diagram Interchange Model (DIM) 0.1 and 0.2 support.
//!
//! DIM is the boundary between model-holding tools and the engine
//! (specification: `docs/dim/SPEC.md`). A DIM document is an ELK JSON
//! graph extended with node `content` blocks, edge semantic `style`,
//! and the DIM 0.2 EXPRESS-G formation vocabulary (node shapes and
//! bars, line and endpoint glyphs, positioned labels, links and
//! document metadata); the pipeline is parse -> layout (elkr) -> render
//! (generic SVG). DIM 0.1 documents render byte-identically to before;
//! DIM 0.2 documents render SVG Tiny 1.2 RFC primitives. The output is
//! deterministic: the same document always renders to the same bytes,
//! which is the property the version triple in the specification pins
//! down.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

mod dim02;

pub const DIM_VERSION: &str = "0.2";
/// The DIM document versions this engine parses and renders.
pub const DIM_VERSIONS: &[&str] = &["0.1", "0.2"];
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
    let attrs =
        format!(" data-etassia-svg-sha256=\"{hash}\" data-etassia-version-triple=\"{triple}\"");
    match svg.find('>') {
        Some(pos) => format!("{}{}{}", &svg[..pos], attrs, &svg[pos..]),
        None => svg.to_string(),
    }
}

pub(crate) fn escape_attr(text: &str) -> String {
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

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DimDocument {
    pub dim: String,
    pub notation: String,
    pub graph: DimGraph,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The wire shape `DimDocument` deserializes from; `Deserialize` for
/// `DimDocument` is implemented by hand so the field vocabulary can be
/// checked per DIM version before the typed model sees it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DimDocumentData {
    dim: String,
    notation: String,
    graph: DimGraph,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

impl<'de> Deserialize<'de> for DimDocument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        document_from_value(value).map_err(serde::de::Error::custom)
    }
}

/// The drawn outline of a node (`shape`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeShape {
    Rect,
    Rounded,
    Ellipse,
}

/// The outline stroke of a node (`stroke`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StrokeStyle {
    Solid,
    Dashed,
}

/// The double vertical rule inside a node edge (`bars`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bars {
    None,
    Left,
    Right,
}

/// The enclosing rectangular frame around a node shape (`frame`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame {
    None,
    Solid,
    Dashed,
}

/// The weight and dash intent of an edge line (`line`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    Solid,
    Dashed,
    Thick,
}

/// An endpoint glyph drawn as SVG primitives at a route end (`ends`, DIM 0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EndGlyph {
    None,
    OpenCircle,
    OpenArrow,
}

/// Where along an edge route a DIM 0.2 label sits: the named anchor, or
/// a fraction of arc length from the source endpoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelPlacement {
    Source,
    Middle,
    Target,
    Fraction(f64),
}

impl std::fmt::Display for LabelPlacement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LabelPlacement::Source => f.write_str("source"),
            LabelPlacement::Middle => f.write_str("middle"),
            LabelPlacement::Target => f.write_str("target"),
            LabelPlacement::Fraction(t) => write!(f, "{t}"),
        }
    }
}

impl Serialize for LabelPlacement {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            LabelPlacement::Source => serializer.serialize_str("source"),
            LabelPlacement::Middle => serializer.serialize_str("middle"),
            LabelPlacement::Target => serializer.serialize_str("target"),
            LabelPlacement::Fraction(t) => serializer.serialize_f64(*t),
        }
    }
}

impl<'de> Deserialize<'de> for LabelPlacement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PlacementVisitor;
        impl<'de> serde::de::Visitor<'de> for PlacementVisitor {
            type Value = LabelPlacement;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("\"source\", \"middle\", \"target\" or a number between 0 and 1")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "source" => Ok(LabelPlacement::Source),
                    "middle" => Ok(LabelPlacement::Middle),
                    "target" => Ok(LabelPlacement::Target),
                    other => Err(E::unknown_variant(other, &["source", "middle", "target"])),
                }
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value))
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value as f64))
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value as f64))
            }
        }
        deserializer.deserialize_any(PlacementVisitor)
    }
}

/// The side of a route a DIM 0.2 label sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelSide {
    Above,
    Below,
    Left,
    Right,
}

/// A DIM 0.2 node or edge link: `{href, title?, target?}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub href: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// DIM 0.2 endpoint glyphs: an omitted key means `none`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EdgeEnds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<EndGlyph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<EndGlyph>,
}

/// A DIM 0.2 positioned edge label (`labels[]`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DimEdgeLabel {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<LabelPlacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<LabelSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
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
#[serde(rename_all = "camelCase", deny_unknown_fields)]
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layout_options: BTreeMap<String, String>,
    /// DIM 0.2 node formation: outline shape, stroke, double bars, frame,
    /// header divider and link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<NodeShape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<StrokeStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<Bars>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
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
    /// DIM 0.2 edge formation: line weight/dash intent, endpoint glyphs,
    /// positioned labels and link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<LineStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<EdgeEnds>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<DimEdgeLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EdgeLabel {
    pub text: String,
}

// ---- parsing and version-aware validation ----

const DOCUMENT_KEYS_01: &[&str] = &["dim", "notation", "graph"];
const DOCUMENT_KEYS_02: &[&str] = &["dim", "notation", "graph", "title", "description"];
const GRAPH_KEYS: &[&str] = &["id", "children", "edges", "layoutOptions"];
const NODE_KEYS_01: &[&str] = &[
    "id",
    "x",
    "y",
    "width",
    "height",
    "content",
    "children",
    "ports",
    "layoutOptions",
];
const NODE_KEYS_02: &[&str] = &[
    "id",
    "x",
    "y",
    "width",
    "height",
    "content",
    "children",
    "ports",
    "layoutOptions",
    "shape",
    "stroke",
    "bars",
    "frame",
    "divider",
    "link",
];
const CONTENT_KEYS: &[&str] = &["kind", "text", "role"];
const PORT_KEYS: &[&str] = &["id", "x", "y", "width", "height", "side", "index"];
const LINK_KEYS: &[&str] = &["href", "title", "target"];
const EDGE_KEYS_01: &[&str] = &[
    "id",
    "sources",
    "targets",
    "label",
    "style",
    "sections",
    "layoutOptions",
];
const EDGE_KEYS_02: &[&str] = &[
    "id",
    "sources",
    "targets",
    "label",
    "style",
    "sections",
    "layoutOptions",
    "line",
    "ends",
    "labels",
    "link",
];
const EDGE_LABEL_KEYS: &[&str] = &["text"];
const ENDS_KEYS: &[&str] = &["source", "target"];
const LABEL_KEYS: &[&str] = &[
    "text",
    "placement",
    "side",
    "offset",
    "role",
    "width",
    "height",
];

pub fn parse(input: &str) -> Result<DimDocument, DimError> {
    let value: serde_json::Value =
        serde_json::from_str(input).map_err(|e| DimError::Json(e.to_string()))?;
    document_from_value(value)
}

fn document_from_value(value: serde_json::Value) -> Result<DimDocument, DimError> {
    if !value.is_object() {
        return Err(DimError::Json(
            "a DIM document must be a JSON object".into(),
        ));
    }
    let version = match value.get("dim") {
        Some(serde_json::Value::String(version)) if DIM_VERSIONS.contains(&version.as_str()) => {
            version.clone()
        }
        Some(serde_json::Value::String(version)) => {
            return Err(DimError::Unsupported(format!(
                "DIM version {version} is not supported; this engine speaks 0.1 and 0.2"
            )))
        }
        Some(other) => {
            return Err(DimError::Unsupported(format!(
                "DIM version {} is not supported; this engine speaks 0.1 and 0.2",
                other
            )))
        }
        None => return Err(DimError::Json("missing field `dim`".into())),
    };
    validate_vocabulary(&value, &version)?;
    let data: DimDocumentData =
        serde_json::from_value(value).map_err(|e| DimError::Json(e.to_string()))?;
    let doc = DimDocument {
        dim: data.dim,
        notation: data.notation,
        graph: data.graph,
        title: data.title,
        description: data.description,
    };
    validate_semantics(&doc)?;
    Ok(doc)
}

fn check_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    what: &str,
    version: &str,
) -> Result<(), DimError> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(DimError::Json(format!(
                "unknown field `{key}` in {what} for DIM {version}; expected one of: {}",
                allowed.join(", ")
            )));
        }
    }
    Ok(())
}

/// Reject members outside the vocabulary of the document's DIM version.
/// Each object is closed: 0.1 admits only the 0.1 members, 0.2 admits the
/// 0.1 members plus the DIM 0.2 formation vocabulary.
fn validate_vocabulary(value: &serde_json::Value, version: &str) -> Result<(), DimError> {
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let document_keys = if version == "0.1" {
        DOCUMENT_KEYS_01
    } else {
        DOCUMENT_KEYS_02
    };
    check_keys(object, document_keys, "the DIM document", version)?;
    if let Some(graph) = object.get("graph").and_then(serde_json::Value::as_object) {
        check_keys(graph, GRAPH_KEYS, "the graph", version)?;
        if let Some(children) = graph.get("children").and_then(serde_json::Value::as_array) {
            for (i, child) in children.iter().enumerate() {
                validate_node_vocabulary(child, version, &format!("children[{i}]"))?;
            }
        }
        if let Some(edges) = graph.get("edges").and_then(serde_json::Value::as_array) {
            for (i, edge) in edges.iter().enumerate() {
                validate_edge_vocabulary(edge, version, &format!("edges[{i}]"))?;
            }
        }
    }
    Ok(())
}

fn validate_node_vocabulary(
    value: &serde_json::Value,
    version: &str,
    path: &str,
) -> Result<(), DimError> {
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let keys = if version == "0.1" {
        NODE_KEYS_01
    } else {
        NODE_KEYS_02
    };
    check_keys(object, keys, path, version)?;
    if let Some(content) = object.get("content").and_then(serde_json::Value::as_array) {
        for block in content {
            if let Some(block) = block.as_object() {
                check_keys(block, CONTENT_KEYS, &format!("{path}.content"), version)?;
            }
        }
    }
    if let Some(ports) = object.get("ports").and_then(serde_json::Value::as_array) {
        for port in ports {
            if let Some(port) = port.as_object() {
                check_keys(port, PORT_KEYS, &format!("{path}.ports"), version)?;
            }
        }
    }
    if version != "0.1" {
        if let Some(link) = object.get("link").and_then(serde_json::Value::as_object) {
            check_keys(link, LINK_KEYS, &format!("{path}.link"), version)?;
        }
    }
    if let Some(children) = object.get("children").and_then(serde_json::Value::as_array) {
        for (i, child) in children.iter().enumerate() {
            validate_node_vocabulary(child, version, &format!("{path}.children[{i}]"))?;
        }
    }
    Ok(())
}

fn validate_edge_vocabulary(
    value: &serde_json::Value,
    version: &str,
    path: &str,
) -> Result<(), DimError> {
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let keys = if version == "0.1" {
        EDGE_KEYS_01
    } else {
        EDGE_KEYS_02
    };
    check_keys(object, keys, path, version)?;
    if let Some(label) = object.get("label").and_then(serde_json::Value::as_object) {
        check_keys(label, EDGE_LABEL_KEYS, &format!("{path}.label"), version)?;
    }
    if version != "0.1" {
        if let Some(ends) = object.get("ends").and_then(serde_json::Value::as_object) {
            check_keys(ends, ENDS_KEYS, &format!("{path}.ends"), version)?;
        }
        if let Some(labels) = object.get("labels").and_then(serde_json::Value::as_array) {
            for (i, label) in labels.iter().enumerate() {
                if let Some(label) = label.as_object() {
                    check_keys(label, LABEL_KEYS, &format!("{path}.labels[{i}]"), version)?;
                }
            }
        }
        if let Some(link) = object.get("link").and_then(serde_json::Value::as_object) {
            check_keys(link, LINK_KEYS, &format!("{path}.link"), version)?;
        }
    }
    Ok(())
}

/// Schema-level constraints the typed model cannot express (non-empty
/// strings, the label placement fraction range, non-negative label
/// sizes). Applied to DIM 0.2 documents; DIM 0.1 keeps its established
/// acceptance.
fn validate_semantics(doc: &DimDocument) -> Result<(), DimError> {
    if doc.dim != "0.2" {
        return Ok(());
    }
    let mut notation = doc.notation.chars();
    let notation_ok = matches!(notation.next(), Some(c) if c.is_ascii_lowercase())
        && notation.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if !notation_ok {
        return Err(DimError::Json(format!(
            "notation `{}` must match ^[a-z][a-z0-9_-]*$",
            doc.notation
        )));
    }
    fn check_node(node: &DimNode) -> Result<(), DimError> {
        if node.id.is_empty() {
            return Err(DimError::Json("node `id` must not be empty".into()));
        }
        for port in &node.ports {
            if port.id.is_empty() {
                return Err(DimError::Json(format!(
                    "node `{}`: port id must not be empty",
                    node.id
                )));
            }
            if !matches!(
                port.side.as_str(),
                "NORTH" | "SOUTH" | "EAST" | "WEST" | "UNDEFINED"
            ) {
                return Err(DimError::Json(format!(
                    "node `{}`: port `{}` side `{}` must be NORTH, SOUTH, EAST, WEST or UNDEFINED",
                    node.id, port.id, port.side
                )));
            }
        }
        for block in &node.content {
            if block.kind != "label" {
                return Err(DimError::Json(format!(
                    "node `{}`: content kind `{}` is not `label`",
                    node.id, block.kind
                )));
            }
            if block.text.is_empty() {
                return Err(DimError::Json(format!(
                    "node `{}`: content text must not be empty",
                    node.id
                )));
            }
            if !matches!(
                block.role.as_str(),
                "title" | "member" | "stereotype" | "note"
            ) {
                return Err(DimError::Json(format!(
                    "node `{}`: unknown content role `{}`; expected one of: title, member, stereotype, note",
                    node.id, block.role
                )));
            }
        }
        if let Some(link) = &node.link {
            if link.href.is_empty() {
                return Err(DimError::Json(format!(
                    "node `{}`: link href must not be empty",
                    node.id
                )));
            }
        }
        for child in &node.children {
            check_node(child)?;
        }
        Ok(())
    }
    for node in &doc.graph.children {
        check_node(node)?;
    }
    for edge in &doc.graph.edges {
        if edge.sources.is_empty() || edge.targets.is_empty() {
            return Err(DimError::Json(format!(
                "edge `{}`: sources and targets must not be empty",
                edge.id
            )));
        }
        if let Some(link) = &edge.link {
            if link.href.is_empty() {
                return Err(DimError::Json(format!(
                    "edge `{}`: link href must not be empty",
                    edge.id
                )));
            }
        }
        for label in &edge.labels {
            if label.text.is_empty() {
                return Err(DimError::Json(format!(
                    "edge `{}`: label text must not be empty",
                    edge.id
                )));
            }
            if let Some(LabelPlacement::Fraction(fraction)) = label.placement {
                if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
                    return Err(DimError::Json(format!(
                        "edge `{}`: label placement {fraction} is outside 0..1",
                        edge.id
                    )));
                }
            }
            if let Some(width) = label.width {
                if !width.is_finite() || width < 0.0 {
                    return Err(DimError::Json(format!(
                        "edge `{}`: label width must be a non-negative number",
                        edge.id
                    )));
                }
            }
            if let Some(height) = label.height {
                if !height.is_finite() || height < 0.0 {
                    return Err(DimError::Json(format!(
                        "edge `{}`: label height must be a non-negative number",
                        edge.id
                    )));
                }
            }
            if let Some(offset) = label.offset {
                if !offset.is_finite() {
                    return Err(DimError::Json(format!(
                        "edge `{}`: label offset must be a finite number",
                        edge.id
                    )));
                }
            }
        }
    }
    Ok(())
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

pub(crate) fn dim_node_to_elk(node: &DimNode) -> elkr::ElkNode {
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
        // Node shapes are applied by the DIM renderer after layout, matching
        // the established DIM 0.1/0.2 byte geometry.
        shape: None,
    }
}

pub(crate) fn dim_port_to_elk(port: &DimPort) -> elkr::elk::ElkPort {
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
pub(crate) fn edge_label_size(text: &str) -> (f64, f64) {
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
                placement: None,
                side: None,
                offset: None,
                role: None,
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
/// pair. DIM 0.1 documents take the original 0.1 renderer (byte
/// identical); DIM 0.2 documents take the formation renderer.
pub fn render(input: &str) -> Result<String, DimError> {
    let doc = parse(input)?;
    if doc.dim == "0.2" {
        dim02::render(&doc)
    } else {
        let mut laid = to_elk_graph(&doc);
        elkr::apply(&mut laid).map_err(|e| DimError::Layout(e.to_string()))?;
        render_svg(&doc, &laid)
    }
}

// ---- SVG emission ----

/// Ruby-style float text: one to three decimals, no bare integers.
/// Negative zero prints as `0.0` so viewBox offsets never show `-0.0`.
pub(crate) fn f(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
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
    (
        b.min_x,
        b.min_y,
        b.max_x - b.min_x + 1.0,
        b.max_y - b.min_y + 1.0,
    )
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
    let placed = laid_edge.labels.first().and_then(|l| l.x.zip(l.y));
    let (cx, top) = placed.unwrap_or_else(|| {
        let my = (section.start_point.y + section.end_point.y) / 2.0;
        (
            (section.start_point.x + section.end_point.x) / 2.0,
            my - th / 2.0,
        )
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
        let (w, h) = (laid_n.width.unwrap_or(ew), laid_n.height.unwrap_or(eh));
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

pub(crate) fn xml_escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
