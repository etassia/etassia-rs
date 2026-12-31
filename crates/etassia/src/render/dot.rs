//! Graphviz DOT input: the common digraph/graph subset translated to Mermaid
//! flowchart source and rendered through the deterministic flowchart engine.

use crate::Error;
use std::collections::{HashMap, HashSet};

const HEADER: &str = r#"(?s)\A\s*(?:strict\s+)?(di)?graph(?:\s+(?:"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_]*))?\s*\{"#;
const RANKDIR: &str = r#"(?i)\Arankdir\s*=\s*"?\s*(LR|RL|TB|BT)\s*"?\z"#;
const WORD_ID: &str = r#"\A[A-Za-z0-9_.]+\z"#;

fn fail(message: impl Into<String>) -> Error {
    Error::Parse {
        class: "ParseError".into(),
        message: format!("dot: {}", message.into()),
        line: 0,
        col: 0,
    }
}

/// Whether the raw source claims to be a DOT graph.
pub fn claims(source: &str) -> bool {
    regex::Regex::new(HEADER).map(|re| re.is_match(source)).unwrap_or(false)
}

/// Render a DOT source through the flowchart renderer.
pub fn render(source: &str) -> Result<String, Error> {
    let translated = translate(source)?;
    super::flowchart::render(&translated)
}

/// Translate the supported DOT subset into Mermaid flowchart source.
pub fn translate(source: &str) -> Result<String, Error> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned = strip_comments(&normalized)?;
    let header_re = regex::Regex::new(HEADER).map_err(|e| fail(e.to_string()))?;
    let caps = header_re
        .captures(&cleaned)
        .ok_or_else(|| fail("expected a digraph or graph header"))?;
    let directed = caps.get(1).is_some();
    let open = caps.get(0).map(|m| m.end()).unwrap_or(0) - 1;
    let close = cleaned
        .rfind('}')
        .ok_or_else(|| fail("missing closing brace"))?;
    if close <= open {
        return Err(fail("missing closing brace"));
    }
    if !cleaned[close + 1..].trim().is_empty() {
        return Err(fail("trailing text after graph body"));
    }
    let body = &cleaned[open + 1..close];
    let rank_re = regex::Regex::new(r"(?s)\{\s*rank\s*=\s*same\s*;?([^{}]*)\}").map_err(|e| fail(e.to_string()))?;
    let sub_re = regex::Regex::new(r#"(?s)\bsubgraph\s+(?:"[^"]*"|[A-Za-z0-9_]+)?\s*\{([^{}]*)\}"#).map_err(|e| fail(e.to_string()))?;
    let body = sub_re.replace_all(&rank_re.replace_all(body, "$1"), "$1").into_owned();
    let mut translator = Translator::new();
    for stmt in split_statements(&body)? {
        translator.parse_statement(&stmt, directed)?;
    }
    Ok(translator.render())
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '\x0b')
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn strip_comments(text: &str) -> Result<String, Error> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut quote = false;
    while i < chars.len() {
        let ch = chars[i];
        let nxt = chars.get(i + 1).copied();
        if quote {
            out.push(ch);
            if ch == '\\' {
                if let Some(n) = nxt {
                    out.push(n);
                }
                i += 2;
                continue;
            }
            if ch == '"' {
                quote = false;
            }
            i += 1;
        } else if ch == '"' {
            quote = true;
            out.push(ch);
            i += 1;
        } else if ch == '/' && nxt == Some('/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && nxt == Some('*') {
            let mut j = i + 2;
            let mut closed = false;
            while j + 1 < chars.len() {
                if chars[j] == '*' && chars[j + 1] == '/' {
                    i = j + 2;
                    closed = true;
                    break;
                }
                j += 1;
            }
            if !closed {
                return Err(fail("unterminated comment"));
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    if quote {
        return Err(fail("unterminated string"));
    }
    Ok(out)
}

fn split_statements(body: &str) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut quote = false;
    let mut escape = false;
    let mut bracket = 0i32;
    for ch in body.chars() {
        if quote {
            buf.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                quote = false;
            }
        } else if ch == '"' {
            quote = true;
            buf.push(ch);
        } else if ch == '[' {
            bracket += 1;
            buf.push(ch);
        } else if ch == ']' {
            bracket -= 1;
            if bracket < 0 {
                return Err(fail("unmatched ]"));
            }
            buf.push(ch);
        } else if ch == '{' {
            return Err(fail("nested subgraphs are not supported"));
        } else if ch == '}' {
            return Err(fail("unexpected }"));
        } else if (ch == ';' || ch == '\n') && bracket == 0 {
            out.push(std::mem::take(&mut buf));
        } else {
            buf.push(ch);
        }
    }
    if bracket != 0 {
        return Err(fail("unterminated attribute list"));
    }
    out.push(buf);
    Ok(out
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

#[derive(Clone)]
struct Node {
    label: String,
    shape: Option<String>,
}

struct Edge {
    from: String,
    to: String,
    directed: bool,
    label: Option<String>,
}

struct Translator {
    nodes: Vec<(String, Node)>,
    edges: Vec<Edge>,
    ids: HashMap<String, String>,
    used: HashSet<String>,
    next_id: usize,
    direction: String,
    default_shape: Option<String>,
}

impl Translator {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            ids: HashMap::new(),
            used: HashSet::new(),
            next_id: 0,
            direction: "TD".into(),
            default_shape: None,
        }
    }

    fn parse_statement(
        &mut self,
        stmt: &str,
        _directed: bool,
    ) -> Result<(), Error> {
        let (main, attrs) = split_attrs(stmt)?;
        if main.is_empty() {
            return Err(fail("empty statement"));
        }
        let lower = main.to_ascii_lowercase();
        if matches!(lower.as_str(), "node" | "edge" | "graph") {
            self.parse_default(&lower, &attrs);
            return Ok(());
        }
        let assign_re = regex::Regex::new(r"\A[A-Za-z_][A-Za-z0-9_]*\s*=").map_err(|e| fail(e.to_string()))?;
        if assign_re.is_match(&main) && !main.to_ascii_lowercase().starts_with("rankdir") {
            return Ok(());
        }
        let rank_re = regex::Regex::new(RANKDIR).map_err(|e| fail(e.to_string()))?;
        if let Some(caps) = rank_re.captures(&main) {
            let value = caps[1].to_ascii_uppercase();
            self.direction = if value == "TB" { "TD".into() } else { value };
            return Ok(());
        }
        let (parts, arrows) = split_chain(&main)?;
        if arrows.is_empty() {
            if parts.len() != 1 {
                return Err(fail(format!("unexpected statement: {main}")));
            }
            let id = parse_node_id(&parts[0])?;
            self.add_node(&id, &attrs)?;
            return Ok(());
        }
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() {
                return Err(fail("invalid edge endpoint"));
            }
            let id = parse_node_id(part)?;
            self.add_node(&id, &HashMap::new())?;
            if index < arrows.len() {
                let from = parse_node_id(&parts[index])?;
                let to = parse_node_id(&parts[index + 1])?;
                self.edges.push(Edge {
                    from,
                    to,
                    directed: arrows[index] == "->",
                    label: attrs.get("label").and_then(|v| v.clone()),
                });
            }
        }
        Ok(())
    }

    fn parse_default(&mut self, main: &str, attrs: &HashMap<String, Option<String>>) {
        if main == "node" {
            if let Some(Some(shape)) = attrs.get("shape") {
                self.default_shape = Some(shape.clone());
            }
        } else if main == "graph" {
            if let Some(Some(rank)) = attrs.get("rankdir") {
                let value = rank.to_ascii_uppercase();
                if matches!(value.as_str(), "LR" | "RL" | "TB" | "BT") {
                    self.direction = if value == "TB" { "TD".into() } else { value };
                }
            }
        }
    }

    fn add_node(
        &mut self,
        raw: &str,
        attrs: &HashMap<String, Option<String>>,
    ) -> Result<(), Error> {
        if !self.nodes.iter().any(|(name, _)| name == raw) {
            self.nodes.push((
                raw.to_string(),
                Node {
                    label: raw.to_string(),
                    shape: self.default_shape.clone(),
                },
            ));
        }
        let node = &mut self
            .nodes
            .iter_mut()
            .find(|(name, _)| name == raw)
            .expect("node just inserted")
            .1;
        if let Some(Some(label)) = attrs.get("label") {
            node.label = label.clone();
        }
        if let Some(Some(shape)) = attrs.get("shape") {
            node.shape = Some(shape.clone());
        }
        Ok(())
    }

    fn mermaid_id(&mut self, raw: &str) -> String {
        if let Some(id) = self.ids.get(raw) {
            return id.clone();
        }
        let bare = raw
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_')
            .unwrap_or(false)
            && raw.chars().all(is_word);
        let mut candidate = if bare && !self.used.contains(raw) {
            raw.to_string()
        } else {
            String::new()
        };
        if candidate.is_empty() {
            loop {
                self.next_id += 1;
                let name = format!("node{}", self.next_id);
                if !self.used.contains(&name) {
                    candidate = name;
                    break;
                }
            }
        }
        self.ids.insert(raw.to_string(), candidate.clone());
        self.used.insert(candidate.clone());
        candidate
    }

    fn node_syntax(&mut self, raw: &str) -> String {
        let node = self
            .nodes
            .iter()
            .find(|(name, _)| name == raw)
            .map(|(_, n)| n.clone())
            .expect("node exists");
        let id = self.mermaid_id(raw);
        let label = node.label.replace('"', "&quot;");
        match node.shape.as_deref().unwrap_or("").to_ascii_lowercase().as_str() {
            "diamond" => format!("{id}{{\"{label}\"}}"),
            "circle" | "ellipse" | "oval" => format!("{id}((\"{label}\"))"),
            "rounded" | "stadium" | "roundrectangle" => format!("{id}(\"{label}\")"),
            _ => format!("{id}[\"{label}\"]"),
        }
    }

    fn edge_syntax(&self, edge: &Edge) -> String {
        let from = self.ids.get(&edge.from).cloned().unwrap_or_default();
        let to = self.ids.get(&edge.to).cloned().unwrap_or_default();
        let op = if edge.directed { "-->" } else { "---" };
        match edge.label.as_deref() {
            Some(label) if !label.is_empty() => {
                format!("  {from} {op}|{}| {to}", label.replace('"', "&quot;"))
            }
            _ => format!("  {from} {op} {to}"),
        }
    }

    fn render(self) -> String {
        let mut lines = vec![format!("flowchart {}", self.direction)];
        let order: Vec<String> = self.nodes.iter().map(|(name, _)| name.clone()).collect();
        let mut t = self;
        for raw in &order {
            let syntax = t.node_syntax(raw);
            lines.push(format!("  {syntax}"));
        }
        for edge in &t.edges {
            lines.push(t.edge_syntax(edge));
        }
        lines.join("\n")
    }
}

fn split_attrs(stmt: &str) -> Result<(String, HashMap<String, Option<String>>), Error> {
    let chars: Vec<char> = stmt.chars().collect();
    let mut open = None;
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if quote {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == '"' {
                quote = false;
            }
        } else if ch == '"' {
            quote = true;
        } else if ch == '[' && open.is_none() {
            open = Some(i);
        }
        i += 1;
    }
    let Some(open) = open else {
        return Ok((stmt.trim().to_string(), HashMap::new()));
    };
    let close = chars
        .iter()
        .rposition(|c| *c == ']')
        .ok_or_else(|| fail("malformed attribute list"))?;
    if close <= open {
        return Err(fail("malformed attribute list"));
    }
    let trailing: String = chars[close + 1..].iter().collect();
    if !trailing.trim().is_empty() {
        return Err(fail("trailing text after attributes"));
    }
    let main: String = chars[..open].iter().collect();
    let attr_text: String = chars[open + 1..close].iter().collect();
    Ok((main.trim().to_string(), parse_attrs(&attr_text)?))
}

fn parse_attrs(text: &str) -> Result<HashMap<String, Option<String>>, Error> {
    let chars: Vec<char> = text.chars().collect();
    let mut attrs = HashMap::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (is_space(chars[i]) || chars[i] == ',') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        while i < chars.len() && is_word(chars[i]) {
            i += 1;
        }
        let key: String = chars[start..i].iter().collect::<String>().to_ascii_lowercase();
        if key.is_empty() {
            return Err(fail("invalid attribute"));
        }
        while i < chars.len() && is_space(chars[i]) {
            i += 1;
        }
        let mut value = None;
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && is_space(chars[i]) {
                i += 1;
            }
            if i < chars.len() && chars[i] == '"' {
                i += 1;
                let mut val = String::new();
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        val.push(chars[i + 1]);
                        i += 2;
                    } else {
                        val.push(chars[i]);
                        i += 1;
                    }
                }
                if i >= chars.len() {
                    return Err(fail("unterminated attribute string"));
                }
                i += 1;
                value = Some(val);
            } else if chars[i] == '<' {
                let start = i;
                let mut depth = 0i32;
                while i < chars.len() {
                    if chars[i] == '<' {
                        depth += 1;
                    } else if chars[i] == '>' {
                        depth -= 1;
                    }
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                }
                if depth != 0 {
                    return Err(fail("unterminated HTML label"));
                }
                let raw: String = chars[start..i].iter().collect();
                value = Some(strip_html(&raw));
            } else {
                let start = i;
                while i < chars.len() && !(is_space(chars[i]) || chars[i] == ',') {
                    i += 1;
                }
                value = Some(chars[start..i].iter().collect());
            }
        }
        attrs.insert(key, value);
        while i < chars.len() && !(is_space(chars[i]) || chars[i] == ',') {
            i += 1;
        }
        if i < chars.len() && chars[i] == ',' {
            i += 1;
        }
    }
    Ok(attrs)
}

fn strip_html(raw: &str) -> String {
    let inner = if raw.len() >= 2 { &raw[1..raw.len() - 1] } else { "" };
    let tag_re = regex::Regex::new(r"<[^>]*>").expect("html tag pattern");
    tag_re
        .replace_all(inner, "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .trim()
        .to_string()
}

fn split_chain(main: &str) -> Result<(Vec<String>, Vec<String>), Error> {
    let chars: Vec<char> = main.chars().collect();
    let mut parts = Vec::new();
    let mut arrows = Vec::new();
    let mut buf = String::new();
    let mut quote = false;
    let mut escape = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if quote {
            buf.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                quote = false;
            }
            i += 1;
        } else if ch == '"' {
            quote = true;
            buf.push(ch);
            i += 1;
        } else if (ch == '-' && i + 1 < chars.len() && (chars[i + 1] == '>' || chars[i + 1] == '-')) {
            parts.push(buf.trim().to_string());
            arrows.push(format!("{}{}", chars[i], chars[i + 1]));
            buf.clear();
            i += 2;
        } else {
            buf.push(ch);
            i += 1;
        }
    }
    if quote {
        return Err(fail("unterminated string"));
    }
    parts.push(buf.trim().to_string());
    Ok((parts, arrows))
}

fn parse_node_id(text: &str) -> Result<String, Error> {
    let s = text.trim();
    if s.is_empty() {
        return Err(fail("missing node id"));
    }
    if s.starts_with('"') {
        let chars: Vec<char> = s.chars().collect();
        let mut out = String::new();
        let mut i = 1;
        let mut closed = false;
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
            } else if chars[i] == '"' {
                i += 1;
                closed = true;
                break;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        if !closed {
            return Err(fail("malformed quoted node id"));
        }
        let rest: String = chars[i..].iter().collect();
        if !rest.is_empty() {
            let port_re = regex::Regex::new(r"\A\s*:\s*[A-Za-z0-9_.-]+\z").map_err(|e| fail(e.to_string()))?;
            if !port_re.is_match(&rest) {
                return Err(fail("malformed quoted node id"));
            }
        }
        return Ok(out);
    }
    let id = s.split(':').next().unwrap_or("").to_string();
    let word_re = regex::Regex::new(WORD_ID).map_err(|e| fail(e.to_string()))?;
    if !word_re.is_match(&id) {
        return Err(fail(format!("invalid node id: {text}")));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_a_simple_digraph() {
        let source = "digraph G {\n  rankdir=LR;\n  node [shape=box];\n  A [label=\"Start\"];\n  B [label=\"End\", shape=diamond];\n  A -> B [label=\"go\"];\n}\n";
        let expected = "flowchart LR\n  A[\"Start\"]\n  B{\"End\"}\n  A -->|go| B";
        assert_eq!(translate(source).unwrap(), expected);
        assert!(render(source).unwrap().starts_with("<svg"));
    }

    #[test]
    fn flattens_simple_subgraphs_and_rejects_nested() {
        let source = "digraph G {\n  subgraph cluster_0 { label=\"Group\"; A -> B; }\n}\n";
        assert!(render(source).unwrap().starts_with("<svg"));
        let err = translate("digraph G { subgraph S { subgraph T { A -> B } } }").unwrap_err();
        assert!(matches!(err, Error::Parse { .. }));
    }

    #[test]
    fn supports_html_labels_and_ports() {
        let source = "digraph G {\n  A [label=<Hello <B>World</B>>];\n  \"B node\":p1 -> A;\n}\n";
        let expected = "flowchart TD\n  A[\"Hello World\"]\n  node1[\"B node\"]\n  node1 --> A";
        assert_eq!(translate(source).unwrap(), expected);
    }

    #[test]
    fn accepts_rank_same_block() {
        let source = "digraph G {\n  { rank=same; A; B; }\n  A -> B;\n}\n";
        assert!(render(source).unwrap().starts_with("<svg"));
    }
}
