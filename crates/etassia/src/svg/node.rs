//! SVG node tree and serializer (Ruby `Etassia::Svg::{Element,Group,Text,Document}`).

use super::escape::{escape_text, valid_name, write_escaped};
use std::borrow::Cow;
use super::number::{read_num, round4, ruby_float, write_num};

/// Attributes every element emits first, in this order. `opacity` is never
/// emitted: it is folded into `fill-opacity` / `stroke-opacity`.
const BASE: [&str; 8] =
    ["id", "class", "transform", "fill", "fill-opacity", "stroke", "stroke-width", "stroke-opacity"];
const TEXT_ATTRS: [&str; 11] = [
    "x",
    "y",
    "text-anchor",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "text-decoration",
    "textLength",
    "lengthAdjust",
    "xml:space",
];
const TSPAN_ATTRS: [&str; 7] = [
    "x",
    "y",
    "font-weight",
    "font-style",
    "font-family",
    "font-size",
    "text-decoration",
];

/// One SVG element (`rect`, `g`, `text`, ...). Build with [`Elem::new`] and
/// chain [`attr`](Elem::attr) / [`num`](Elem::num) / [`child`](Elem::child).
///
/// Attribute order in the output is fixed by the serializer (common
/// attributes first, then the rest in insertion order), so callers need not
/// care about the order they set them in.
#[derive(Debug, Clone, PartialEq)]
pub struct Elem {
    tag: Cow<'static, str>,
    attrs: Vec<(Cow<'static, str>, String)>,
    text: String,
    children: Vec<Elem>,
}

impl Elem {
    /// A new element with the given tag name and no attributes.
    pub fn new(tag: impl Into<Cow<'static, str>>) -> Self {
        Elem { tag: tag.into(), attrs: vec![], text: String::new(), children: vec![] }
    }

    /// Sets (or replaces) a string attribute. The value is escaped on output.
    pub fn attr(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<String>) -> Self {
        self.set(name, value.into());
        self
    }

    /// Sets a numeric attribute rendered as Ruby `Float#to_s` (`10.0`).
    pub fn num(self, name: impl Into<Cow<'static, str>>, value: f64) -> Self {
        self.attr(name, ruby_float(value))
    }

    /// Sets a numeric attribute rendered as `Numbers.write` (rounded to 4
    /// decimals, then `Float#to_s`).
    pub fn num4(self, name: impl Into<Cow<'static, str>>, value: f64) -> Self {
        self.attr(name, write_num(value))
    }

    /// Appends literal text content (escaped on output). Used by `text`/`tspan`.
    pub fn content(mut self, text: &str) -> Self {
        self.text.push_str(text);
        self
    }

    /// Appends a child element (a `g` child, or a `tspan` of a `text`).
    pub fn child(mut self, e: Elem) -> Self {
        self.children.push(e);
        self
    }

    /// Wraps this element in an SVG `<a>` anchor when `href` is set.
    /// `_self` is the default and is not written; `_blank` gets `rel`.
    pub fn link_wrap(self, href: Option<&str>, title: Option<&str>, target: Option<&str>) -> Self {
        let Some(href) = href.filter(|h| !h.is_empty()) else { return self };
        let target = target.filter(|t| !t.is_empty() && *t != "_self");
        let mut anchor = Elem::new("a").attr("href", href);
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            anchor = anchor.attr("title", t);
        }
        if let Some(t) = target {
            anchor = anchor.attr("target", t);
            if t == "_blank" {
                anchor = anchor.attr("rel", "noopener");
            }
        }
        anchor.child(self)
    }

    /// Appends a child element in place.
    pub fn push(&mut self, e: Elem) {
        self.children.push(e);
    }

    /// The number of child elements.
    pub fn children_len(&self) -> usize {
        self.children.len()
    }

    /// Inserts a child element at `at`, shifting the rest down.
    pub fn insert_child(&mut self, at: usize, e: Elem) {
        let at = at.min(self.children.len());
        self.children.insert(at, e);
    }

    /// In-place [`attr`](Elem::attr).
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: String) {
        let name = name.into();
        match self.attrs.iter_mut().find(|(n, _)| n == &name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name, value)),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n.as_ref() == name).map(|(_, v)| v.as_str())
    }

    fn composed(&self, name: &str) -> Option<String> {
        let comp = self.get(name).map(str::to_string);
        let Some(whole) = self.get("opacity").and_then(read_num) else { return comp };
        let part = match &comp {
            None => Some(1.0),
            Some(c) => read_num(c),
        };
        let Some(part) = part else { return comp };
        if !(whole.is_finite() && part.is_finite()) {
            return comp;
        }
        Some(write_num(part.clamp(0.0, 1.0) * whole.clamp(0.0, 1.0)))
    }

    fn baseline_shift(&self) -> f64 {
        let baseline = self.get("dominant-baseline").map(str::trim).unwrap_or("");
        let ems = if baseline.eq_ignore_ascii_case("middle") || baseline.eq_ignore_ascii_case("central") {
            0.35
        } else if baseline.eq_ignore_ascii_case("hanging") || baseline.eq_ignore_ascii_case("text-before-edge") {
            0.8
        } else if baseline.eq_ignore_ascii_case("text-after-edge") || baseline.eq_ignore_ascii_case("ideographic") {
            -0.2
        } else {
            return 0.0;
        };
        ems * self.get("font-size").and_then(read_num).unwrap_or(16.0)
    }

    fn baseline_y(&self) -> Option<String> {
        let shift = self.baseline_shift();
        let offset = self.get("dy").and_then(read_num);
        if shift == 0.0 && offset.is_none() {
            return self.get("y").map(str::to_string);
        }
        let computed = self.get("y").and_then(read_num).unwrap_or(0.0) + offset.unwrap_or(0.0) + shift;
        if computed.is_finite() { Some(write_num(computed)) } else { self.get("y").map(str::to_string) }
    }

    fn push_attr(&self, out: &mut String, name: &str, value: &str) {
        assert!(valid_name(name), "not a valid attribute name: {name:?}");
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        write_escaped(value, true, out);
        out.push('"');
    }

    /// Writes the ordered attribute set for this element. `y_override` is
    /// used by `<text>` child runs carrying a `line-shift`.
    fn write_attrs(&self, out: &mut String, y_override: Option<Option<&str>>) {
        for name in BASE {
            match name {
                "fill-opacity" | "stroke-opacity" => {
                    if let Some(value) = self.composed(name) {
                        self.push_attr(out, name, &value);
                    }
                }
                _ => {
                    if let Some(value) = self.get(name) {
                        self.push_attr(out, name, value);
                    }
                }
            }
        }
        match self.tag.as_ref() {
            "text" => {
                if let Some(offset) = self.get("dx").and_then(read_num) {
                    let computed = self.get("x").and_then(read_num).unwrap_or(0.0) + offset;
                    if computed.is_finite() {
                        let value = write_num(computed);
                        self.push_attr(out, "x", &value);
                    } else if let Some(value) = self.get("x") {
                        self.push_attr(out, "x", value);
                    }
                } else if let Some(value) = self.get("x") {
                    self.push_attr(out, "x", value);
                }
                let shift = self.baseline_shift();
                let offset = self.get("dy").and_then(read_num);
                if shift == 0.0 && offset.is_none() {
                    if let Some(value) = self.get("y") {
                        self.push_attr(out, "y", value);
                    }
                } else if let Some(value) = self.baseline_y() {
                    self.push_attr(out, "y", &value);
                }
                for name in &TEXT_ATTRS[2..] {
                    if let Some(value) = self.get(name) {
                        self.push_attr(out, name, value);
                    }
                }
            }
            "tspan" => {
                for name in TSPAN_ATTRS {
                    let value = if name == "y" {
                        match y_override {
                            Some(None) => continue,
                            Some(Some(value)) => Some(value),
                            None => self.get(name),
                        }
                    } else {
                        self.get(name)
                    };
                    if let Some(value) = value {
                        self.push_attr(out, name, value);
                    }
                }
            }
            _ => {
                let mut wrote_y = false;
                for (name, value) in &self.attrs {
                    if BASE.contains(&name.as_ref()) || name.as_ref() == "opacity" {
                        continue;
                    }
                    if name.as_ref() == "y" {
                        wrote_y = true;
                        match y_override {
                            Some(None) => continue,
                            Some(Some(value)) => {
                                self.push_attr(out, "y", value);
                                continue;
                            }
                            None => {}
                        }
                    }
                    self.push_attr(out, name.as_ref(), value);
                }
                if !wrote_y {
                    if let Some(Some(value)) = y_override {
                        self.push_attr(out, "y", value);
                    }
                }
            }
        }
    }

    fn write_indent(out: &mut String, depth: usize) {
        for _ in 0..depth {
            out.push_str("  ");
        }
    }

    /// Writes this element's entry (indented for `depth`, matching `entries()`).
    fn write_entry(&self, out: &mut String, depth: usize, y_override: Option<Option<&str>>) {
        match self.tag.as_ref() {
            "g" if self.children.is_empty() => {
                out.push_str("<g");
                self.write_attrs(out, y_override);
                out.push_str("/>");
            }
            "g" => {
                out.push_str("<g");
                self.write_attrs(out, y_override);
                out.push('>');
                for child in &self.children {
                    out.push('\n');
                    Self::write_indent(out, depth + 1);
                    child.write_entry(out, depth + 1, None);
                }
                out.push('\n');
                Self::write_indent(out, depth);
                out.push_str("</g>");
            }
            "a" if self.children.is_empty() => {
                out.push_str("<a");
                self.write_attrs(out, y_override);
                out.push_str("/>");
            }
            "a" => {
                out.push_str("<a");
                self.write_attrs(out, y_override);
                out.push('>');
                for child in &self.children {
                    out.push('\n');
                    Self::write_indent(out, depth + 1);
                    child.write_entry(out, depth + 1, None);
                }
                out.push('\n');
                Self::write_indent(out, depth);
                out.push_str("</a>");
            }
            "text" => {
                out.push_str("<text");
                self.write_attrs(out, y_override);
                out.push('>');
                write_escaped(&self.text, false, out);
                let (mut lines, size) = (0i64, self.get("font-size").and_then(read_num).unwrap_or(16.0));
                let base = read_num(self.baseline_y().as_deref().unwrap_or("")).unwrap_or(0.0);
                for run in &self.children {
                    let shift = run.get("line-shift").and_then(|s| s.parse::<i64>().ok());
                    if let Some(shift) = shift {
                        lines += shift;
                        let placed = base + (lines as f64 * 1.2 * size);
                        if placed.is_finite() {
                            let y = ruby_float(round4(placed));
                            run.write_entry(out, 0, Some(Some(&y)));
                        } else {
                            run.write_entry(out, 0, Some(None));
                        }
                    } else if run.tag == "tspan" {
                        run.write_entry(out, 0, None);
                    } else {
                        let mut fragment = String::new();
                        run.write_entry(&mut fragment, 0, None);
                        out.push_str(&fragment);
                    }
                }
                out.push_str("</text>");
            }
            "tspan" => {
                out.push_str("<tspan");
                self.write_attrs(out, y_override);
                out.push('>');
                write_escaped(&self.text, false, out);
                out.push_str("</tspan>");
            }
            tag => {
                out.push('<');
                out.push_str(tag);
                self.write_attrs(out, y_override);
                out.push_str("/>");
            }
        }
    }

    /// Serializes this element as a fragment (newline-joined entries).
    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        self.write_entry(&mut out, 0, None);
        out
    }
}

/// The `<svg>` root: dimensions, optional `overflow`, and child elements.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// Document width (`None` omits the attribute).
    pub width: Option<f64>,
    /// Document height (`None` omits the attribute).
    pub height: Option<f64>,
    /// Explicit `viewBox`; derived as `"0 0 {width} {height}"` (Ruby float text) when `None`.
    pub view_box: Option<String>,
    /// `overflow` presentation attribute, omitted when `None`.
    pub overflow: Option<String>,
    /// Top-level children, in order.
    pub children: Vec<Elem>,
}

impl Document {
    /// A document with a viewBox derived from the given size.
    pub fn new(width: f64, height: f64) -> Self {
        Document { width: Some(width), height: Some(height), view_box: None, overflow: None, children: vec![] }
    }

    /// Appends a top-level element.
    pub fn add(&mut self, e: Elem) {
        self.children.push(e);
    }

    /// Serializes to the exact Ruby `Svg::Document#to_xml` output (no trailing newline).
    pub fn to_xml(&self) -> String {
        let mut out = String::with_capacity(256);
        out.push_str("<svg");
        let vb = self.view_box.clone().or_else(|| match (self.width, self.height) {
            (Some(w), Some(h)) => Some(format!("0 0 {} {}", ruby_float(w), ruby_float(h))),
            _ => None,
        });
        let attrs: [(&str, Option<String>); 8] = [
            ("width", self.width.map(ruby_float)),
            ("height", self.height.map(ruby_float)),
            ("viewBox", vb),
            ("version", Some("1.2".into())),
            ("baseProfile", Some("tiny".into())),
            ("xmlns", Some("http://www.w3.org/2000/svg".into())),
            ("overflow", self.overflow.clone()),
            ("role", Some("img".into())),
        ];
        for (name, value) in attrs {
            if let Some(value) = value {
                out.push('\n');
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                write_escaped(&value, true, &mut out);
                out.push('"');
            }
        }
        out.push('\n');
        out.push('>');
        for child in &self.children {
            out.push('\n');
            child.write_entry(&mut out, 0, None);
        }
        out.push('\n');
        out.push_str("</svg>");
        out
    }
}

/// Serializes a document (alias of [`Document::to_xml`]).
pub fn serialize(doc: &Document) -> String {
    doc.to_xml()
}
