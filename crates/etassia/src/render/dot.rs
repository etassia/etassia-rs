//! Graphviz DOT input: the common digraph/graph subset translated to Mermaid
//! flowchart source and rendered through the deterministic flowchart engine.

use crate::Error;
use std::collections::{HashMap, HashSet};

const HEADER: &str =
    r#"(?s)\A\s*(?:strict\s+)?(di)?graph(?:\s+(?:"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_]*))?\s*\{"#;
const ASSIGNMENT: &str = r#"(?s)\A([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.+)\z"#;
const SUBGRAPH_HEADER: &str = r#"(?i)\Asubgraph(?:\s+("(?:[^"\\]|\\.)*"|[A-Za-z0-9_]+))?\s*\z"#;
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
    regex::Regex::new(HEADER)
        .map(|re| re.is_match(source))
        .unwrap_or(false)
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
    let mut translator = Translator::new();
    let root = {
        let mut parser = BodyParser {
            t: &mut translator,
            chars: body.chars().collect(),
            pos: 0,
            directed,
        };
        parser.parse_container(false)?
    };
    Ok(translator.render(&root))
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
            let rest: String = chars[i + 2..].iter().collect();
            let Some(rel) = rest.find("*/") else {
                return Err(fail("unterminated comment"));
            };
            i += 2 + rest[..rel].chars().count() + 2;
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

#[derive(Default)]
struct Container {
    items: Vec<Item>,
    label: Option<String>,
}

enum Item {
    Node(String),
    Edge(Edge),
    Subgraph(Subgraph),
}

struct Subgraph {
    raw: Option<String>,
    label: Option<String>,
    children: Vec<Item>,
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
    ids: HashMap<String, String>,
    sub_ids: HashMap<String, String>,
    used: HashSet<String>,
    next_id: usize,
    next_sub_id: usize,
    direction: String,
    default_shape: Option<String>,
}

impl Translator {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            ids: HashMap::new(),
            sub_ids: HashMap::new(),
            used: HashSet::new(),
            next_id: 0,
            next_sub_id: 0,
            direction: "TD".into(),
            default_shape: None,
        }
    }

    fn set_direction(&mut self, value: &str) {
        let direction = value.to_ascii_uppercase();
        match direction.as_str() {
            "LR" | "RL" | "BT" => self.direction = direction,
            "TB" => self.direction = "TD".into(),
            _ => {}
        }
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

    fn subgraph_mermaid_id(&mut self, raw: Option<&str>) -> String {
        let key = raw.unwrap_or("subgraph").to_string();
        if let Some(id) = self.sub_ids.get(&key) {
            return id.clone();
        }
        let bare = raw
            .and_then(|r| r.chars().next())
            .map(|c| c.is_ascii_alphabetic() || c == '_')
            .unwrap_or(false)
            && raw.map(|r| r.chars().all(is_word)).unwrap_or(false);
        let mut candidate = if bare && !self.used.contains(raw.unwrap()) {
            raw.unwrap().to_string()
        } else {
            String::new()
        };
        if candidate.is_empty() {
            loop {
                self.next_sub_id += 1;
                let name = format!("subgraph{}", self.next_sub_id);
                if !self.used.contains(&name) {
                    candidate = name;
                    break;
                }
            }
        }
        self.sub_ids.insert(key, candidate.clone());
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
        let label = escape_label(&node.label);
        match node
            .shape
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "diamond" => format!("{id}{{\"{label}\"}}"),
            "circle" | "ellipse" | "oval" => format!("{id}((\"{label}\"))"),
            "rounded" | "stadium" | "roundrectangle" => format!("{id}(\"{label}\")"),
            _ => format!("{id}[\"{label}\"]"),
        }
    }

    fn edge_syntax(&self, edge: &Edge, indent: &str) -> String {
        let from = self.ids.get(&edge.from).cloned().unwrap_or_default();
        let to = self.ids.get(&edge.to).cloned().unwrap_or_default();
        let op = if edge.directed { "-->" } else { "---" };
        match edge.label.as_deref() {
            Some(label) if !label.is_empty() => {
                format!("{indent}{from} {op}|{}| {to}", escape_label(label))
            }
            _ => format!("{indent}{from} {op} {to}"),
        }
    }

    fn render(&mut self, root: &Container) -> String {
        let mut lines = vec![format!("flowchart {}", self.direction)];
        self.render_items(&root.items, &mut lines, 0);
        lines.join("\n")
    }

    fn render_items(&mut self, items: &[Item], lines: &mut Vec<String>, depth: usize) {
        let indent = "  ".repeat(depth + 1);
        let nodes: Vec<String> = items
            .iter()
            .filter_map(|item| match item {
                Item::Node(raw) => Some(raw.clone()),
                _ => None,
            })
            .collect();
        let subgraphs: Vec<&Subgraph> = items
            .iter()
            .filter_map(|item| match item {
                Item::Subgraph(sub) => Some(sub),
                _ => None,
            })
            .collect();
        let edges: Vec<&Edge> = items
            .iter()
            .filter_map(|item| match item {
                Item::Edge(edge) => Some(edge),
                _ => None,
            })
            .collect();
        for raw in &nodes {
            let syntax = self.node_syntax(raw);
            lines.push(format!("{indent}{syntax}"));
        }
        for subgraph in subgraphs {
            let id = self.subgraph_mermaid_id(subgraph.raw.as_deref());
            let title = match subgraph.label.as_deref() {
                Some(label) if !label.is_empty() => label.to_string(),
                _ => id.clone(),
            };
            lines.push(format!("{indent}subgraph {id}[{}]", escape_label(&title)));
            self.render_items(&subgraph.children, lines, depth + 1);
            lines.push(format!("{indent}end"));
        }
        for edge in edges {
            lines.push(self.edge_syntax(edge, &indent));
        }
    }
}

fn escape_label(text: &str) -> String {
    text.replace('"', "&quot;")
}

struct BodyParser<'a> {
    t: &'a mut Translator,
    chars: Vec<char>,
    pos: usize,
    directed: bool,
}

impl<'a> BodyParser<'a> {
    fn parse_container(&mut self, nested: bool) -> Result<Container, Error> {
        let mut container = Container::default();
        let mut buf = String::new();
        let mut quote = false;
        let mut escape = false;
        let mut bracket = 0i32;
        while let Some(&ch) = self.chars.get(self.pos) {
            self.pos += 1;
            if quote {
                buf.push(ch);
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == '"' {
                    quote = false;
                }
                continue;
            }
            match ch {
                '"' => {
                    quote = true;
                    buf.push(ch);
                }
                '[' => {
                    bracket += 1;
                    buf.push(ch);
                }
                ']' => {
                    bracket -= 1;
                    if bracket < 0 {
                        return Err(fail("unmatched ]"));
                    }
                    buf.push(ch);
                }
                '{' => {
                    if bracket != 0 {
                        return Err(fail("unexpected {"));
                    }
                    let header = buf.trim().to_string();
                    buf.clear();
                    let child = self.parse_container(true)?;
                    self.attach_block(&mut container, &header, child)?;
                }
                '}' => {
                    if bracket != 0 {
                        return Err(fail("unexpected }"));
                    }
                    if !nested {
                        return Err(fail("unexpected }"));
                    }
                    self.flush_statement(&mut buf, &mut container)?;
                    return Ok(container);
                }
                ';' | '\n' if bracket == 0 => {
                    self.flush_statement(&mut buf, &mut container)?;
                    buf.clear();
                }
                _ => buf.push(ch),
            }
        }
        if quote {
            return Err(fail("unterminated string"));
        }
        if bracket != 0 {
            return Err(fail("unterminated attribute list"));
        }
        if nested {
            return Err(fail("missing closing brace"));
        }
        self.flush_statement(&mut buf, &mut container)?;
        Ok(container)
    }

    fn attach_block(
        &mut self,
        container: &mut Container,
        header: &str,
        child: Container,
    ) -> Result<(), Error> {
        let header = header.trim();
        if header.is_empty() {
            container.items.extend(child.items);
            return Ok(());
        }
        let re = regex::Regex::new(SUBGRAPH_HEADER).map_err(|e| fail(e.to_string()))?;
        let caps = re
            .captures(header)
            .ok_or_else(|| fail(format!("unexpected block header: {header}")))?;
        let raw = caps.get(1).map(|m| unquote_value(m.as_str()));
        let cluster = raw
            .as_deref()
            .map(|r| r.to_ascii_lowercase().starts_with("cluster"))
            .unwrap_or(false)
            || child.label.is_some();
        if cluster {
            let label = child.label.clone().or_else(|| raw.clone());
            container.items.push(Item::Subgraph(Subgraph {
                raw,
                label,
                children: child.items,
            }));
        } else {
            container.items.extend(child.items);
        }
        Ok(())
    }

    fn flush_statement(
        &mut self,
        buf: &mut String,
        container: &mut Container,
    ) -> Result<(), Error> {
        let stmt = buf.trim().to_string();
        if stmt.is_empty() {
            return Ok(());
        }
        self.parse_statement(&stmt, container)
    }

    fn parse_statement(&mut self, stmt: &str, container: &mut Container) -> Result<(), Error> {
        let (main, attrs) = split_attrs(stmt)?;
        if main.is_empty() {
            return Err(fail("empty statement"));
        }
        let lower = main.to_ascii_lowercase();
        if matches!(lower.as_str(), "node" | "edge" | "graph") {
            self.parse_default(&lower, &attrs, container);
            return Ok(());
        }
        let assign_re = regex::Regex::new(ASSIGNMENT).map_err(|e| fail(e.to_string()))?;
        if let Some(caps) = assign_re.captures(&main) {
            let key = caps[1].to_ascii_lowercase();
            let value = unquote_value(&caps[2]);
            match key.as_str() {
                "rankdir" => self.t.set_direction(&value),
                "label" => container.label = Some(value),
                _ => {}
            }
            return Ok(());
        }
        let (parts, arrows) = split_chain(&main)?;
        if arrows.is_empty() && parts.len() != 1 {
            return Err(fail(format!("unexpected statement: {main}")));
        }
        if arrows.is_empty() {
            let id = parse_node_id(&parts[0])?;
            self.add_node(&id, &attrs, container);
            return Ok(());
        }
        let label = combined_edge_label(&attrs);
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() {
                return Err(fail("invalid edge endpoint"));
            }
            let id = parse_node_id(part)?;
            self.add_node(&id, &HashMap::new(), container);
            if index < arrows.len() {
                let from = parse_node_id(&parts[index])?;
                let to = parse_node_id(&parts[index + 1])?;
                container.items.push(Item::Edge(Edge {
                    from,
                    to,
                    directed: arrows[index] == "->",
                    label: label.clone(),
                }));
            }
        }
        let _ = self.directed;
        Ok(())
    }

    fn parse_default(
        &mut self,
        main: &str,
        attrs: &HashMap<String, Option<String>>,
        container: &mut Container,
    ) {
        if main == "node" {
            if let Some(Some(shape)) = attrs.get("shape") {
                self.t.default_shape = Some(shape.clone());
            }
        } else if main == "graph" {
            if let Some(Some(rank)) = attrs.get("rankdir") {
                self.t.set_direction(rank);
            }
            if let Some(Some(label)) = attrs.get("label") {
                container.label = Some(label.clone());
            }
        }
    }

    fn add_node(
        &mut self,
        raw: &str,
        attrs: &HashMap<String, Option<String>>,
        container: &mut Container,
    ) {
        if !self.t.nodes.iter().any(|(name, _)| name == raw) {
            self.t.nodes.push((
                raw.to_string(),
                Node {
                    label: raw.to_string(),
                    shape: self.t.default_shape.clone(),
                },
            ));
            container.items.push(Item::Node(raw.to_string()));
        }
        if let Some(Some(label)) = attrs.get("label") {
            if let Some((_, node)) = self.t.nodes.iter_mut().find(|(name, _)| name == raw) {
                node.label = label.clone();
            }
        }
        if let Some(Some(shape)) = attrs.get("shape") {
            if let Some((_, node)) = self.t.nodes.iter_mut().find(|(name, _)| name == raw) {
                node.shape = Some(shape.clone());
            }
        }
    }
}

fn combined_edge_label(attrs: &HashMap<String, Option<String>>) -> Option<String> {
    let parts: Vec<String> = ["taillabel", "label", "headlabel"]
        .iter()
        .filter_map(|key| attrs.get(*key).and_then(|v| v.clone()))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("<br/>"))
    }
}

fn unquote_value(text: &str) -> String {
    let s = text.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        s.to_string()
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
        let key: String = chars[start..i]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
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
                value = Some(html_to_mermaid(&raw));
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

enum HtmlToken {
    Tag { name: String, closing: bool },
    Text(String),
}

fn tokenize_html(text: &str) -> Vec<HtmlToken> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text.as_bytes()[i] == b'<' {
            if let Some(rel) = text[i + 1..].find('>') {
                let end = i + 1 + rel;
                let body = text[i + 1..end].trim();
                let closing = body.starts_with('/');
                let body = if closing { &body[1..] } else { body };
                let name = body
                    .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                out.push(HtmlToken::Tag { name, closing });
                i = end + 1;
            } else {
                out.push(HtmlToken::Text(text[i..].to_string()));
                break;
            }
        } else {
            let next = text[i..].find('<').map(|rel| i + rel).unwrap_or(text.len());
            out.push(HtmlToken::Text(text[i..next].to_string()));
            i = next;
        }
    }
    out
}

fn html_to_mermaid(raw: &str) -> String {
    let inner = if raw.len() >= 2 && raw.starts_with('<') && raw.ends_with('>') {
        &raw[1..raw.len() - 1]
    } else {
        raw
    };
    let tokens = tokenize_html(inner);
    let has_table = tokens
        .iter()
        .any(|token| matches!(token, HtmlToken::Tag { name, closing: false } if name == "table"));
    let lines = if has_table {
        table_html_lines(&tokens)
    } else {
        inline_html_lines(&tokens)
    };
    lines
        .iter()
        .map(|line| collapse_html_line(line))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("<br/>")
}

fn inline_html_lines(tokens: &[HtmlToken]) -> Vec<String> {
    let mut text = String::new();
    for token in tokens {
        match token {
            HtmlToken::Text(value) => text.push_str(&decode_html_entities(value)),
            HtmlToken::Tag { name, .. } if name == "br" => text.push('\n'),
            _ => {}
        }
    }
    split_html_lines(&text)
}

fn table_html_lines(tokens: &[HtmlToken]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if is_tag(&tokens[i], "table", Some(false)) {
            let (mut parsed, next) = parse_html_table(tokens, i + 1);
            lines.append(&mut parsed);
            i = next;
        } else {
            i += 1;
        }
    }
    lines
}

fn is_tag(token: &HtmlToken, name: &str, closing: Option<bool>) -> bool {
    matches!(
        token,
        HtmlToken::Tag { name: n, closing: c }
            if n == name && closing.map(|want| *c == want).unwrap_or(true)
    )
}

fn parse_html_table(tokens: &[HtmlToken], mut i: usize) -> (Vec<String>, usize) {
    let mut lines = Vec::new();
    let mut row: Vec<Vec<String>> = Vec::new();
    while i < tokens.len() {
        if is_tag(&tokens[i], "table", Some(true)) {
            flush_html_row(&mut lines, &mut row);
            return (lines, i + 1);
        } else if is_tag(&tokens[i], "tr", Some(true)) {
            flush_html_row(&mut lines, &mut row);
            row.clear();
            i += 1;
        } else if is_tag(&tokens[i], "td", Some(false)) || is_tag(&tokens[i], "th", Some(false)) {
            let (cell, next) = parse_html_cell(tokens, i + 1);
            row.push(cell);
            i = next;
        } else if is_tag(&tokens[i], "table", Some(false)) {
            let (mut nested, next) = parse_html_table(tokens, i + 1);
            lines.append(&mut nested);
            i = next;
        } else {
            i += 1;
        }
    }
    flush_html_row(&mut lines, &mut row);
    (lines, i)
}

fn parse_html_cell(tokens: &[HtmlToken], mut i: usize) -> (Vec<String>, usize) {
    let mut lines = Vec::new();
    let mut plain = String::new();
    let mut depth = 0usize;
    while i < tokens.len() {
        if is_tag(&tokens[i], "td", None) || is_tag(&tokens[i], "th", None) {
            let closing = matches!(tokens[i], HtmlToken::Tag { closing: true, .. });
            if closing {
                if depth == 0 {
                    lines.extend(split_html_lines(&decode_html_entities(&plain)));
                    return (lines, i + 1);
                }
                depth -= 1;
            } else {
                depth += 1;
            }
            i += 1;
        } else if is_tag(&tokens[i], "table", Some(true)) {
            i += 1;
        } else if is_tag(&tokens[i], "table", Some(false)) {
            lines.extend(split_html_lines(&decode_html_entities(&plain)));
            plain.clear();
            let (mut nested, next) = parse_html_table(tokens, i + 1);
            lines.append(&mut nested);
            i = next;
        } else if is_tag(&tokens[i], "br", None) {
            plain.push('\n');
            i += 1;
        } else if let HtmlToken::Text(value) = &tokens[i] {
            plain.push_str(&decode_html_entities(value));
            i += 1;
        } else {
            i += 1;
        }
    }
    lines.extend(split_html_lines(&decode_html_entities(&plain)));
    (lines, i)
}

fn flush_html_row(lines: &mut Vec<String>, row: &mut Vec<Vec<String>>) {
    if row.is_empty() {
        return;
    }
    if row.iter().all(|cell| cell.len() <= 1) {
        let text = row
            .iter()
            .filter_map(|cell| cell.first())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            lines.push(text);
        }
    } else {
        for cell in row.iter() {
            lines.extend(cell.iter().cloned());
        }
    }
}

fn split_html_lines(text: &str) -> Vec<String> {
    text.split('\n')
        .map(collapse_html_line)
        .filter(|line| !line.is_empty())
        .collect()
}

fn collapse_html_line(line: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for ch in line.chars() {
        if matches!(ch, ' ' | '\t' | '\r' | '\x0c') {
            if !in_space && !out.is_empty() {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out.trim().to_string()
}

fn decode_html_entities(text: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < text.len() {
        if text.as_bytes()[i] == b'&' {
            if let Some(rel) = text[i..].find(';') {
                let semi = i + rel;
                if let Some(decoded) = decode_html_entity(&text[i + 1..semi]) {
                    out.push_str(&decoded);
                    i = semi + 1;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn decode_html_entity(entity: &str) -> Option<String> {
    if entity.len() < 2 {
        return None;
    }
    let lower = entity.to_ascii_lowercase();
    match lower.as_str() {
        "lt" => return Some("<".into()),
        "gt" => return Some(">".into()),
        "amp" => return Some("&".into()),
        "quot" => return Some("\"".into()),
        "apos" => return Some("'".into()),
        "nbsp" => return Some(" ".into()),
        _ => {}
    }
    let code = if let Some(hex) = lower.strip_prefix("#x") {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(dec) = lower.strip_prefix('#') {
        dec.parse::<u32>().ok()?
    } else {
        return None;
    };
    if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
        return None;
    }
    char::from_u32(code).map(|c| c.to_string())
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
        } else if ch == '-' && i + 1 < chars.len() && (chars[i + 1] == '>' || chars[i + 1] == '-') {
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
            let port_re = regex::Regex::new(r"\A\s*:\s*[A-Za-z0-9_.-]+\z")
                .map_err(|e| fail(e.to_string()))?;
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
    fn renders_clusters_and_accepts_nested_subgraphs() {
        let source = "digraph G {\n  subgraph cluster_0 { label=\"Group\"; A -> B; }\n}\n";
        let expected = "flowchart TD\n  subgraph cluster_0[Group]\n    A[\"A\"]\n    B[\"B\"]\n    A --> B\n  end";
        assert_eq!(translate(source).unwrap(), expected);
        let svg = render(source).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("Group"));
        let nested = translate("digraph G { subgraph S { subgraph T { A -> B } } }").unwrap();
        assert_eq!(nested, "flowchart TD\n  A[\"A\"]\n  B[\"B\"]\n  A --> B");
    }

    #[test]
    fn supports_html_labels_and_ports() {
        let source = "digraph G {\n  A [label=<Hello <B>World</B>>];\n  \"B node\":p1 -> A;\n}\n";
        let expected = "flowchart TD\n  A[\"Hello World\"]\n  node1[\"B node\"]\n  node1 --> A";
        assert_eq!(translate(source).unwrap(), expected);
    }

    #[test]
    fn decodes_html_tables_entities_and_head_tail_labels() {
        let source = "digraph G {\n  Entity [label=<<TABLE><TR><TD><B>Entity</B></TD></TR><TR><TD>+id : Identifier&#91;1&#93;</TD></TR></TABLE>>];\n  A:out -> Entity:in [label=\"links\", taillabel=\"1\", headlabel=\"*\"];\n}\n";
        let out = translate(source).unwrap();
        assert!(
            out.contains("Entity[\"Entity<br/>+id : Identifier[1]\"]"),
            "{out}"
        );
        assert!(out.contains("A -->|1<br/>links<br/>*| Entity"), "{out}");
    }

    #[test]
    fn accepts_rank_same_block() {
        let source = "digraph G {\n  { rank=same; A; B; }\n  A -> B;\n}\n";
        assert!(render(source).unwrap().starts_with("<svg"));
    }
}
