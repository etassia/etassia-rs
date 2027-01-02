//! D2 0.12 declarative diagram input. Parses the core shape/container/edge
//! language and renders it through the deterministic flowchart (or sequence)
//! engine.

use crate::Error;
use std::collections::{HashMap, HashSet};

fn fail(message: impl Into<String>, line: usize) -> Error {
    Error::Parse {
        class: "ParseError".into(),
        message: format!("d2: {}", message.into()),
        line,
        col: 0,
    }
}

/// Whether the raw source claims to be a D2 diagram.
pub fn claims(source: &str) -> bool {
    crate::parse::detect_d2(source)
}

/// Render a D2 source through the flowchart or sequence renderer.
pub fn render(source: &str) -> Result<String, Error> {
    if !claims(source) {
        return Err(Error::Parse {
            class: "DiagramTypeError".into(),
            message: "Unable to detect diagram type from source. Source must start with a D2 declaration."
                .into(),
            line: 1,
            col: 0,
        });
    }
    let translated = translate(source)?;
    let rendered = if translated.starts_with("sequenceDiagram") {
        super::sequence::render(&translated)?
    } else {
        super::flowchart::render(&translated)?
    };
    Ok(crate::accessibility::apply(&rendered, &translated))
}

/// Translate D2 source into Mermaid source.
pub fn translate(source: &str) -> Result<String, Error> {
    let tokens = tokenize(source)?;
    let mut parser = Parser::new(tokens);
    parser.parse_map(0)?;
    parser.resolve_edges();
    let lines = parser.render();
    Ok(format!("{}\n", lines.join("\n")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Word,
    Str,
    Colon,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Semicolon,
    Newline,
    Arrow,
}

#[derive(Clone)]
struct Token {
    kind: TokKind,
    value: String,
    line: usize,
}

const ARROWS: [&str; 6] = ["<->", "->", "<-", "--", "-*", "*-"];

fn match_arrow(chars: &[char], i: usize) -> Option<&'static str> {
    for arrow in ARROWS {
        let arrow_chars: Vec<char> = arrow.chars().collect();
        if i + arrow_chars.len() <= chars.len()
            && chars[i..i + arrow_chars.len()] == arrow_chars[..]
        {
            return Some(arrow);
        }
    }
    None
}

fn tokenize(text: &str) -> Result<Vec<Token>, Error> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    let len = chars.len();
    while i < len {
        let ch = chars[i];
        if ch == '\n' {
            tokens.push(Token { kind: TokKind::Newline, value: String::new(), line });
            line += 1;
            i += 1;
        } else if matches!(ch, ' ' | '\t' | '\u{0c}' | '\u{0b}' | '\r') {
            i += 1;
        } else if ch == '#' {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '"' || ch == '\'' {
            let (next, next_line, token) = read_string(&chars, i, line, ch)?;
            tokens.push(token);
            i = next;
            line = next_line;
        } else if ch == '|' {
            let Some(offset) = chars[i + 1..].iter().position(|&c| c == '|') else {
                return Err(fail("unterminated block string", line));
            };
            let close = i + 1 + offset;
            let raw: String = chars[i + 1..close].iter().collect();
            let newlines = raw.matches('\n').count();
            let mut cleaned = raw;
            if cleaned.starts_with("md") {
                cleaned = strip_md_marker(&cleaned);
            }
            line += newlines;
            tokens.push(Token { kind: TokKind::Str, value: cleaned, line });
            i = close + 1;
        } else if let Some(arrow) = match_arrow(&chars, i) {
            tokens.push(Token { kind: TokKind::Arrow, value: arrow.into(), line });
            i += arrow.chars().count();
        } else if matches!(ch, '{' | '}' | ':' | ';' | '[' | ']' | '(' | ')') {
            let kind = match ch {
                '{' => TokKind::LBrace,
                '}' => TokKind::RBrace,
                ':' => TokKind::Colon,
                ';' => TokKind::Semicolon,
                '[' => TokKind::LBracket,
                ']' => TokKind::RBracket,
                '(' => TokKind::LParen,
                _ => TokKind::RParen,
            };
            tokens.push(Token { kind, value: ch.to_string(), line });
            i += 1;
        } else {
            let start = i;
            while i < len {
                let c = chars[i];
                if matches!(
                    c,
                    ' ' | '\t' | '\n' | '\r' | '\u{0c}' | '\u{0b}' | '#' | '{' | '}' | ':' | ';'
                        | '[' | ']' | '(' | ')' | '"' | '\'' | '|'
                ) {
                    break;
                }
                if match_arrow(&chars, i).is_some() {
                    break;
                }
                i += 1;
            }
            if i > start {
                let word: String = chars[start..i].iter().collect();
                tokens.push(Token { kind: TokKind::Word, value: word, line });
            } else {
                i += 1;
            }
        }
    }
    Ok(tokens)
}

fn strip_md_marker(raw: &str) -> String {
    let rest = &raw[2..];
    let trimmed = rest.trim_start_matches([' ', '\t']);
    if let Some(after_nl) = trimmed.strip_prefix('\n') {
        after_nl.to_string()
    } else if trimmed.len() != rest.len() {
        trimmed.to_string()
    } else {
        rest.strip_prefix('\n').unwrap_or(rest).to_string()
    }
}

fn read_string(
    chars: &[char],
    start: usize,
    start_line: usize,
    quote: char,
) -> Result<(usize, usize, Token), Error> {
    let mut i = start + 1;
    let mut line = start_line;
    let mut value = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let nxt = chars.get(i + 1).copied().unwrap_or('\\');
            match nxt {
                'n' => value.push('\n'),
                't' => value.push('\t'),
                'r' => value.push('\r'),
                '"' | '\'' | '\\' => value.push(nxt),
                other => {
                    value.push('\\');
                    value.push(other);
                }
            }
            i += 2;
        } else if c == quote {
            i += 1;
            return Ok((
                i,
                line,
                Token { kind: TokKind::Str, value, line: start_line },
            ));
        } else {
            if c == '\n' {
                line += 1;
            }
            value.push(c);
            i += 1;
        }
    }
    Err(fail("unterminated string", start_line))
}

#[derive(Clone)]
struct Key {
    segments: Vec<String>,
    raw: String,
    quoted: bool,
}

#[derive(Clone)]
struct Node {
    id: String,
    parent: Option<usize>,
    children: Vec<usize>,
    label: Option<String>,
    shape: Option<String>,
    style: HashMap<String, String>,
    classes: Vec<String>,
    direction: Option<String>,
    layout: Option<String>,
    props: HashMap<String, String>,
}

impl Node {
    fn new(id: &str, parent: Option<usize>) -> Self {
        Self {
            id: id.to_string(),
            parent,
            children: Vec::new(),
            label: None,
            shape: None,
            style: HashMap::new(),
            classes: Vec::new(),
            direction: None,
            layout: None,
            props: HashMap::new(),
        }
    }
}

#[derive(Clone, Default)]
struct ClassDef {
    label: Option<String>,
    shape: Option<String>,
    style: HashMap<String, String>,
    props: HashMap<String, String>,
}

#[derive(Clone)]
struct Edge {
    source_ref: Key,
    target_ref: Key,
    scope: usize,
    op: String,
    label: Option<String>,
    style: HashMap<String, String>,
    source: Option<usize>,
    target: Option<usize>,
}

const RESERVED_FIRST: [&str; 22] = [
    "shape",
    "label",
    "style",
    "class",
    "direction",
    "near",
    "link",
    "icon",
    "width",
    "height",
    "layout",
    "vars",
    "classes",
    "plugins",
    "constraint",
    "tooltip",
    "source-arrowhead",
    "target-arrowhead",
    "grid-columns",
    "grid-rows",
    "grid-gap",
    "label.near",
];

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    nodes: Vec<Node>,
    classes: HashMap<String, ClassDef>,
    vars: HashMap<String, String>,
    edges: Vec<Edge>,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            nodes: vec![Node::new("", None)],
            classes: HashMap::new(),
            vars: HashMap::new(),
            edges: Vec::new(),
        }
    }

    fn peek(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn skip_seps(&mut self) {
        while matches!(
            self.peek(0).map(|t| t.kind),
            Some(TokKind::Newline | TokKind::Semicolon)
        ) {
            self.advance();
        }
    }

    fn line_of(&self, offset: usize) -> usize {
        self.peek(offset).map(|t| t.line).unwrap_or(0)
    }

    fn expect(&mut self, kind: TokKind, name: &str) -> Result<Token, Error> {
        let line = self.line_of(0);
        match self.advance() {
            Some(token) if token.kind == kind => Ok(token),
            _ => Err(fail(format!("expected {name}"), line)),
        }
    }

    fn parse_map(&mut self, node: usize) -> Result<(), Error> {
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            self.parse_statement(node)?;
        }
        Ok(())
    }

    fn parse_statement(&mut self, node: usize) -> Result<(), Error> {
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LParen) {
            self.skip_line();
            return Ok(());
        }
        let Some(key) = self.read_key() else {
            return Err(fail("expected a key", self.line_of(0)));
        };
        if glob_key(&key) {
            self.skip_glob_statement();
            return Ok(());
        }
        if self.peek(0).is_some_and(|t| t.kind == TokKind::Arrow) {
            return self.parse_connection(node, key);
        }
        if self.peek(0).is_some_and(|t| t.kind == TokKind::Colon) {
            self.advance();
            return self.parse_key_value(node, key);
        }
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            let child = self.resolve_node_path(node, &key, true);
            return self.parse_node_block(child);
        }
        self.skip_line();
        Ok(())
    }

    fn read_key(&mut self) -> Option<Key> {
        let token = self.peek(0)?.clone();
        if !matches!(token.kind, TokKind::Word | TokKind::Str) {
            return None;
        }
        self.advance();
        if token.kind == TokKind::Str {
            Some(Key {
                segments: vec![token.value.clone()],
                raw: token.value,
                quoted: true,
            })
        } else {
            let segments: Vec<String> = token
                .value
                .split('.')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            Some(Key { segments, raw: token.value, quoted: false })
        }
    }

    fn skip_glob_statement(&mut self) {
        let mut depth = 0i32;
        loop {
            let Some(token) = self.peek(0).cloned() else {
                break;
            };
            match token.kind {
                TokKind::LBrace => {
                    depth += 1;
                    self.advance();
                }
                TokKind::RBrace => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    self.advance();
                    if depth == 0 {
                        break;
                    }
                }
                TokKind::Newline | TokKind::Semicolon if depth == 0 => {
                    self.advance();
                    break;
                }
                _ => {
                    self.advance();
                }
            }
        }
    }

    fn skip_line(&mut self) {
        while let Some(token) = self.peek(0).cloned() {
            if matches!(token.kind, TokKind::Newline | TokKind::Semicolon | TokKind::RBrace) {
                break;
            }
            if token.kind == TokKind::LBrace {
                self.advance();
                self.skip_balanced_block();
                return;
            }
            self.advance();
        }
    }

    fn skip_balanced_block(&mut self) {
        let mut depth = 1i32;
        while depth > 0 {
            let Some(token) = self.advance() else {
                break;
            };
            match token.kind {
                TokKind::LBrace => depth += 1,
                TokKind::RBrace => depth -= 1,
                _ => {}
            }
        }
    }

    fn reserved_key(&self, key: &Key) -> bool {
        if key.quoted || key.segments.is_empty() {
            return false;
        }
        let first = key.segments[0].as_str();
        RESERVED_FIRST.contains(&first)
            || key.raw.starts_with("style.")
            || key.raw.starts_with("shape.")
            || key.raw.starts_with("grid-")
            || key.raw.starts_with("source-arrowhead")
            || key.raw.starts_with("target-arrowhead")
            || key.raw == "width"
            || key.raw == "height"
    }

    fn parse_key_value(&mut self, node: usize, key: Key) -> Result<(), Error> {
        if self.reserved_key(&key) {
            return self.apply_property_statement(node, &key);
        }
        let child = self.resolve_node_path(node, &key, true);
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            return self.parse_node_block(child);
        }
        if let Some(value) = self.read_value() {
            if !value.is_empty() {
                self.nodes[child].label = Some(value);
            }
        }
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            self.parse_node_block(child)?;
        }
        if self.peek(0).is_some_and(|t| t.kind == TokKind::Newline) {
            self.skip_seps();
        }
        Ok(())
    }

    fn apply_property_statement(&mut self, node: usize, key: &Key) -> Result<(), Error> {
        let raw = key.raw.as_str();
        if node == 0 {
            if let Some(prefix) = raw.strip_prefix("vars.") {
                if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                    self.parse_nested_vars(prefix)?;
                } else {
                    if let Some(value) = self.read_value() {
                        self.vars.insert(prefix.to_string(), value);
                    }
                    self.skip_optional_block();
                }
                return Ok(());
            }
            if let Some(rest) = raw.strip_prefix("classes.") {
                if let Some((name, prop)) = rest.split_once('.') {
                    if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                        if prop == "style" {
                            self.parse_style_block_class(name)?;
                        } else {
                            self.skip_optional_block();
                        }
                    } else {
                        let value = self.read_value();
                        self.skip_optional_block();
                        if let Some(value) = value {
                            self.apply_class_property(name, prop, &value);
                        }
                    }
                    return Ok(());
                }
            }
        }
        if raw == "style" && self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            return self.parse_style_block_node(node);
        }
        if raw == "vars" && self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            return self.parse_vars_block();
        }
        if raw == "classes" && self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            return self.parse_classes_block();
        }
        let value = self.read_value();
        self.skip_optional_block();
        if let Some(value) = value {
            self.apply_property(node, raw, &value);
        }
        Ok(())
    }

    fn apply_property(&mut self, node: usize, key: &str, value: &str) {
        if node == 0 {
            if let Some(prefix) = key.strip_prefix("vars.") {
                self.vars.insert(prefix.to_string(), value.to_string());
                return;
            }
            if let Some(rest) = key.strip_prefix("classes.") {
                if let Some((name, prop)) = rest.split_once('.') {
                    self.apply_class_property(name, prop, value);
                    return;
                }
            }
        }
        match key {
            "label" => self.nodes[node].label = Some(value.to_string()),
            "shape" => self.nodes[node].shape = Some(value.to_string()),
            "direction" => self.nodes[node].direction = Some(value.to_string()),
            "class" => {
                let names = parse_class_names(value);
                self.nodes[node].classes.extend(names);
            }
            "layout" => self.nodes[node].layout = Some(value.to_string()),
            _ => {
                if let Some(style_key) = key.strip_prefix("style.") {
                    self.nodes[node]
                        .style
                        .insert(style_key.to_string(), value.to_string());
                } else {
                    self.nodes[node]
                        .props
                        .insert(key.to_string(), value.to_string());
                }
            }
        }
    }

    fn apply_class_property(&mut self, name: &str, key: &str, value: &str) {
        let entry = self.classes.entry(name.to_string()).or_default();
        match key {
            "label" => entry.label = Some(value.to_string()),
            "shape" => entry.shape = Some(value.to_string()),
            _ => {
                if let Some(style_key) = key.strip_prefix("style.") {
                    entry
                        .style
                        .insert(style_key.to_string(), value.to_string());
                } else {
                    entry.props.insert(key.to_string(), value.to_string());
                }
            }
        }
    }

    fn parse_style_block_node(&mut self, node: usize) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if let Some(value) = self.read_value() {
                self.nodes[node].style.insert(key.raw, value);
            }
            self.skip_optional_block();
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_style_block_class(&mut self, name: &str) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if let Some(value) = self.read_value() {
                self.classes
                    .entry(name.to_string())
                    .or_default()
                    .style
                    .insert(key.raw, value);
            }
            self.skip_optional_block();
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_vars_block(&mut self) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                self.parse_nested_vars(&key.raw)?;
            } else {
                if let Some(value) = self.read_value() {
                    self.vars.insert(key.raw, value);
                }
                self.skip_optional_block();
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_nested_vars(&mut self, prefix: &str) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                self.parse_nested_vars(&format!("{prefix}.{}", key.raw))?;
            } else {
                if let Some(value) = self.read_value() {
                    self.vars.insert(format!("{prefix}.{}", key.raw), value);
                }
                self.skip_optional_block();
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_classes_block(&mut self) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                self.parse_class_block(&key.raw)?;
            } else {
                let value = self.read_value();
                if let Some(value) = value {
                    self.apply_class_property(&key.raw, "label", &value);
                }
                self.skip_optional_block();
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_class_block(&mut self, name: &str) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if key.raw == "style" && self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                self.parse_style_block_class(name)?;
            } else {
                let value = self.read_value();
                self.skip_optional_block();
                if let Some(value) = value {
                    self.apply_class_property(name, &key.raw, &value);
                }
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_node_block(&mut self, node: usize) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        self.parse_map(node)?;
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn read_value(&mut self) -> Option<String> {
        let token = self.peek(0)?.clone();
        if matches!(token.kind, TokKind::Newline | TokKind::Semicolon | TokKind::RBrace) {
            return None;
        }
        if token.kind == TokKind::Str {
            self.advance();
            return Some(token.value);
        }
        let mut parts = Vec::new();
        let mut depth = 0i32;
        loop {
            let Some(t) = self.peek(0).cloned() else {
                break;
            };
            match t.kind {
                TokKind::LBracket | TokKind::LParen => {
                    depth += 1;
                    let _ = self.advance();
                    parts.push(value_text(&t));
                }
                TokKind::RBracket | TokKind::RParen => {
                    depth -= 1;
                    let _ = self.advance();
                    parts.push(value_text(&t));
                }
                TokKind::Newline | TokKind::Semicolon | TokKind::LBrace | TokKind::RBrace
                    if depth <= 0 =>
                {
                    break;
                }
                _ => {
                    let _ = self.advance();
                    parts.push(value_text(&t));
                }
            }
        }
        let text = parts.join(" ").trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn skip_optional_block(&mut self) {
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            self.advance();
            self.skip_balanced_block();
        }
    }

    fn parse_connection(&mut self, scope: usize, first_key: Key) -> Result<(), Error> {
        let mut endpoints = vec![first_key];
        let mut ops = Vec::new();
        while self.peek(0).is_some_and(|t| t.kind == TokKind::Arrow) {
            let op = self.advance().unwrap().value;
            let Some(endpoint) = self.read_key() else {
                return Err(fail("expected connection endpoint", self.line_of(0)));
            };
            ops.push(op);
            endpoints.push(endpoint);
        }
        let mut label = None;
        if self.peek(0).is_some_and(|t| t.kind == TokKind::Colon) {
            self.advance();
            label = self.read_value();
        }
        let mut edge_style = HashMap::new();
        if self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
            edge_style = self.parse_edge_block()?;
        }
        self.skip_line();
        for i in 0..endpoints.len().saturating_sub(1) {
            self.edges.push(Edge {
                source_ref: endpoints[i].clone(),
                target_ref: endpoints[i + 1].clone(),
                scope,
                op: ops[i].clone(),
                label: label.clone(),
                style: edge_style.clone(),
                source: None,
                target: None,
            });
        }
        Ok(())
    }

    fn parse_edge_block(&mut self) -> Result<HashMap<String, String>, Error> {
        let mut style: HashMap<String, String> = HashMap::new();
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if key.raw == "style" && self.peek(0).is_some_and(|t| t.kind == TokKind::LBrace) {
                self.advance();
                self.parse_style_map_into(&mut style)?;
            } else {
                if let Some(value) = self.read_value() {
                    if key.raw.starts_with("style.") {
                        style.insert(key.raw, value);
                    }
                }
                self.skip_optional_block();
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(style
            .into_iter()
            .map(|(k, v)| (k.strip_prefix("style.").unwrap_or(&k).to_string(), v))
            .collect())
    }

    fn parse_style_map_into(&mut self, style: &mut HashMap<String, String>) -> Result<(), Error> {
        loop {
            self.skip_seps();
            if self.peek(0).is_none() || self.peek(0).is_some_and(|t| t.kind == TokKind::RBrace) {
                break;
            }
            let Some(key) = self.read_key() else {
                break;
            };
            self.expect(TokKind::Colon, ":")?;
            if let Some(value) = self.read_value() {
                style.insert(key.raw, value);
            }
            self.skip_optional_block();
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    // --- node paths ----------------------------------------------------

    fn resolve_node_path(&mut self, node: usize, key: &Key, create: bool) -> usize {
        let mut segments = key.segments.clone();
        if segments.is_empty() {
            return node;
        }
        let mut current = node;
        if segments.first().is_some_and(|s| s == "_") {
            current = self.nodes[node].parent.unwrap_or(node);
            segments.remove(0);
            if segments.is_empty() {
                return current;
            }
        }
        for segment in segments {
            let existing = self.nodes[current]
                .children
                .iter()
                .copied()
                .find(|&child| self.nodes[child].id == segment);
            if let Some(child) = existing {
                current = child;
            } else if create {
                let child = self.nodes.len();
                self.nodes.push(Node::new(&segment, Some(current)));
                self.nodes[current].children.push(child);
                current = child;
            } else {
                return node;
            }
        }
        current
    }

    fn resolve_edges(&mut self) {
        let mut path_index: HashMap<String, usize> = HashMap::new();
        self.index_nodes(0, &mut Vec::new(), &mut path_index);
        for i in 0..self.edges.len() {
            let scope = self.edges[i].scope;
            let source_ref = self.edges[i].source_ref.clone();
            let target_ref = self.edges[i].target_ref.clone();
            let source = self.resolve_endpoint(scope, &source_ref, &path_index);
            let target = self.resolve_endpoint(scope, &target_ref, &path_index);
            self.edges[i].source = Some(source);
            self.edges[i].target = Some(target);
        }
    }

    fn index_nodes(
        &self,
        node: usize,
        path: &mut Vec<String>,
        out: &mut HashMap<String, usize>,
    ) {
        if node != 0 {
            out.insert(path.join("\u{1f}"), node);
        }
        for &child in &self.nodes[node].children {
            path.push(self.nodes[child].id.clone());
            self.index_nodes(child, path, out);
            path.pop();
        }
    }

    fn resolve_endpoint(
        &mut self,
        scope: usize,
        key: &Key,
        path_index: &HashMap<String, usize>,
    ) -> usize {
        let mut segments = key.segments.clone();
        let mut base = scope;
        if segments.first().is_some_and(|s| s == "_") {
            base = self.nodes[scope].parent.unwrap_or(scope);
            segments.remove(0);
            if segments.is_empty() {
                return base;
            }
        }
        let mut current = Some(base);
        while let Some(node) = current {
            let mut candidate = self.path_of(node);
            candidate.extend(segments.iter().cloned());
            let joined = candidate.join("\u{1f}");
            if let Some(&found) = path_index.get(&joined) {
                return found;
            }
            if node == 0 {
                break;
            }
            current = self.nodes[node].parent;
        }
        self.resolve_node_path(base, key, true)
    }

    fn path_of(&self, node: usize) -> Vec<String> {
        let mut path = Vec::new();
        let mut current = node;
        while current != 0 {
            path.push(self.nodes[current].id.clone());
            match self.nodes[current].parent {
                Some(parent) => current = parent,
                None => break,
            }
        }
        path.reverse();
        path
    }

    // --- rendering -----------------------------------------------------

    fn render(&self) -> Vec<String> {
        let root_direction = self.nodes[0]
            .direction
            .clone()
            .or_else(|| self.nodes[0].props.get("direction").cloned());
        if self.sequence_diagram() {
            return self.render_sequence();
        }
        let mut lines = vec![format!(
            "flowchart {}",
            direction_code(root_direction.as_deref())
        )];
        self.add_accessibility(&mut lines);
        let (ids, used) = self.assign_ids();
        let ids = ids;
        let _ = used;
        self.emit_children(0, &mut lines, 1, &ids);
        for edge in &self.edges {
            lines.push(self.edge_syntax(edge, 1, &ids));
        }
        self.emit_styles(0, &mut lines, 1, &ids);
        lines
    }

    fn sequence_diagram(&self) -> bool {
        if self.nodes[0].layout.as_deref() == Some("sequence") {
            return true;
        }
        let shape = self.nodes[0].shape.as_deref().unwrap_or("");
        matches!(shape, "sequence" | "sequence-diagram" | "sequence_diagram")
    }

    fn render_sequence(&self) -> Vec<String> {
        let mut lines = vec!["sequenceDiagram".to_string()];
        self.add_accessibility(&mut lines);
        lines.push("autonumber".to_string());
        let (ids, _used) = self.assign_ids();
        for &child in &self.nodes[0].children {
            let shape = self.nodes[child].shape.as_deref().unwrap_or("");
            if matches!(shape, "sequence" | "sequence-diagram" | "sequence_diagram")
                || matches!(self.nodes[child].id.as_str(), "sequence" | "sequence-diagram" | "sequence_diagram")
            {
                continue;
            }
            let label = self.nodes[child]
                .label
                .clone()
                .unwrap_or_else(|| self.nodes[child].id.clone());
            lines.push(format!(
                "participant {} as {}",
                ids[&child],
                sequence_label(&label)
            ));
        }
        for edge in &self.edges {
            let (Some(source), Some(target)) = (edge.source, edge.target) else {
                continue;
            };
            let (Some(src), Some(dst)) = (ids.get(&source), ids.get(&target)) else {
                continue;
            };
            let arrow = sequence_arrow(&edge.op);
            let label = edge
                .label
                .as_deref()
                .unwrap_or("")
                .replace("\r\n", " ")
                .replace(['\r', '\n'], " ");
            if label.is_empty() {
                lines.push(format!("{src}{arrow}{dst}"));
            } else {
                lines.push(format!("{src}{arrow}{dst}: {label}"));
            }
        }
        lines
    }

    fn add_accessibility(&self, lines: &mut Vec<String>) {
        let title = self
            .vars
            .get("d2-config.title")
            .or_else(|| self.vars.get("title"));
        if let Some(title) = title {
            let clean = title.replace("\r\n", " ").replace(['\r', '\n'], " ");
            let clean = clean.trim();
            if !clean.is_empty() {
                lines.push(format!("accTitle: {clean}"));
            }
        }
        let desc = self
            .vars
            .get("d2-config.description")
            .or_else(|| self.vars.get("description"));
        if let Some(desc) = desc {
            let clean = desc.replace("\r\n", " ").replace(['\r', '\n'], " ");
            let clean = clean.trim();
            if !clean.is_empty() {
                lines.push(format!("accDescr: {clean}"));
            }
        }
    }

    fn assign_ids(&self) -> (HashMap<usize, String>, HashSet<String>) {
        let mut ids = HashMap::new();
        let mut used = HashSet::new();
        for &child in &self.nodes[0].children {
            self.assign_node_id(child, &mut ids, &mut used);
        }
        (ids, used)
    }

    fn assign_node_id(
        &self,
        node: usize,
        ids: &mut HashMap<usize, String>,
        used: &mut HashSet<String>,
    ) {
        let path = self.path_of(node);
        let mut raw = path
            .iter()
            .map(|seg| {
                seg.chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
                    .collect::<String>()
            })
            .filter(|seg| !seg.is_empty())
            .collect::<Vec<_>>()
            .join("_");
        if raw.is_empty() || raw.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            raw = format!("n_{raw}");
        }
        let mut candidate = raw.clone();
        let mut n = 2;
        while used.contains(&candidate) {
            candidate = format!("{raw}_{n}");
            n += 1;
        }
        used.insert(candidate.clone());
        ids.insert(node, candidate);
        for &child in &self.nodes[node].children {
            self.assign_node_id(child, ids, used);
        }
    }

    fn emit_children(
        &self,
        node: usize,
        lines: &mut Vec<String>,
        depth: usize,
        ids: &HashMap<usize, String>,
    ) {
        let indent = "  ".repeat(depth);
        for &child in &self.nodes[node].children {
            if !self.nodes[child].children.is_empty() && !self.field_shape(child) {
                self.emit_container(child, lines, depth, &indent, ids);
            } else {
                lines.push(format!("{indent}{}", self.leaf_syntax(child, ids)));
            }
        }
    }

    fn emit_container(
        &self,
        node: usize,
        lines: &mut Vec<String>,
        depth: usize,
        indent: &str,
        ids: &HashMap<usize, String>,
    ) {
        let label = self.nodes[node]
            .label
            .clone()
            .unwrap_or_else(|| self.nodes[node].id.clone());
        lines.push(format!(
            "{indent}subgraph {}[{}]",
            ids[&node],
            escape_label(&label)
        ));
        let inner = "  ".repeat(depth + 1);
        if let Some(direction) = &self.nodes[node].direction {
            lines.push(format!("{inner}direction {}", direction_code(Some(direction))));
        }
        self.emit_children(node, lines, depth + 1, ids);
        lines.push(format!("{indent}end"));
    }

    fn field_shape(&self, node: usize) -> bool {
        matches!(self.resolved_shape(node).as_str(), "sql-table" | "class")
    }

    fn resolved_shape(&self, node: usize) -> String {
        let mut shape = self.nodes[node].shape.clone();
        if shape.as_deref().is_none_or(|s| s.is_empty()) {
            shape = None;
            for name in &self.nodes[node].classes {
                if let Some(entry) = self.classes.get(name) {
                    if entry.shape.as_deref().is_some_and(|s| !s.is_empty()) {
                        shape = entry.shape.clone();
                        break;
                    }
                }
            }
        }
        let mut shape = shape
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "rectangle".to_string());
        if shape == "sql_table" {
            shape = "sql-table".to_string();
        }
        if shape == "sequence_diagram" {
            shape = "sequence-diagram".to_string();
        }
        shape
    }

    fn resolved_style(&self, node: usize) -> HashMap<String, String> {
        let mut style = HashMap::new();
        for name in &self.nodes[node].classes {
            if let Some(entry) = self.classes.get(name) {
                for (k, v) in &entry.style {
                    style.insert(k.clone(), v.clone());
                }
            }
        }
        for (k, v) in &self.nodes[node].style {
            style.insert(k.clone(), v.clone());
        }
        style
    }

    fn resolved_label(&self, node: usize) -> String {
        let mut label = self.nodes[node]
            .label
            .clone()
            .filter(|l| !l.is_empty());
        if label.is_none() {
            for name in &self.nodes[node].classes {
                if let Some(entry) = self.classes.get(name) {
                    if entry.label.as_deref().is_some_and(|l| !l.is_empty()) {
                        label = entry.label.clone();
                        break;
                    }
                }
            }
        }
        let mut label = label.unwrap_or_else(|| self.nodes[node].id.clone());
        if self.field_shape(node) {
            let extra: Vec<String> = self.nodes[node]
                .children
                .iter()
                .map(|&child| {
                    let col = self.nodes[child]
                        .label
                        .clone()
                        .unwrap_or_else(|| self.nodes[child].id.clone());
                    format!("{} {col}", self.nodes[child].id)
                })
                .collect();
            if !extra.is_empty() {
                let mut lines = vec![label];
                lines.extend(extra);
                label = lines.join("\n");
            }
        }
        label
    }

    fn leaf_syntax(&self, node: usize, ids: &HashMap<usize, String>) -> String {
        let id = &ids[&node];
        let label = escape_label(&self.resolved_label(node));
        let shape = self.resolved_shape(node);
        match shape.as_str() {
            "package" | "step" | "callout" => format!("{id}(\"{label}\")"),
            "circle" => format!("{id}((\"{label}\"))"),
            "diamond" => format!("{id}{{\"{label}\"}}"),
            "cylinder" | "stored-data" => format!("{id}[(\"{label}\")]"),
            "person" | "c4-person" | "oval" | "cloud" => format!("{id}([\"{label}\"])"),
            "hexagon" => format!("{id}{{{{\"{label}\"}}}}"),
            "parallelogram" => format!("{id}[/\"{label}\"/]"),
            "queue" => format!("{id}[[\"{label}\"]]"),
            _ => format!("{id}[\"{label}\"]"),
        }
    }

    fn edge_syntax(&self, edge: &Edge, depth: usize, ids: &HashMap<usize, String>) -> String {
        let indent = "  ".repeat(depth);
        let (Some(source), Some(target)) = (edge.source, edge.target) else {
            return String::new();
        };
        let (Some(a), Some(b)) = (ids.get(&source), ids.get(&target)) else {
            return String::new();
        };
        let mut src = a.clone();
        let mut dst = b.clone();
        let op = edge.op.as_str();
        let mut arrow_src = if op.starts_with('<') {
            "<"
        } else if op.starts_with('*') {
            "*"
        } else {
            ""
        };
        let mut arrow_dst = if op.ends_with('>') {
            ">"
        } else if op.ends_with('*') {
            "*"
        } else {
            ""
        };
        if arrow_src == "<" && arrow_dst.is_empty() {
            std::mem::swap(&mut src, &mut dst);
            arrow_src = "";
            arrow_dst = ">";
        }
        let mermaid_op = if arrow_src == "<" && arrow_dst == ">" {
            "<-->"
        } else if arrow_dst == ">" {
            "-->"
        } else if op == "--" {
            "---"
        } else {
            "-->"
        };
        let label = edge.label.clone().unwrap_or_default();
        if label.is_empty() {
            format!("{indent}{src} {mermaid_op} {dst}")
        } else {
            format!(
                "{indent}{src} {mermaid_op}|{}| {dst}",
                escape_label(&label)
            )
        }
    }

    fn emit_styles(
        &self,
        node: usize,
        lines: &mut Vec<String>,
        depth: usize,
        ids: &HashMap<usize, String>,
    ) {
        if self.field_shape(node) {
            return;
        }
        let indent = "  ".repeat(depth);
        for &child in &self.nodes[node].children {
            let style = self.resolved_style(child);
            let mut decls = Vec::new();
            if let Some(fill) = style.get("fill") {
                if valid_paint(fill) {
                    decls.push(format!("fill:{}", paint_value(fill)));
                }
            }
            if let Some(stroke) = style.get("stroke") {
                if valid_paint(stroke) {
                    decls.push(format!("stroke:{}", paint_value(stroke)));
                }
            }
            if self.resolved_shape(child) == "text" {
                if !style.get("fill").is_some_and(|v| valid_paint(v)) {
                    decls.push("fill:none".to_string());
                }
                if !style.get("stroke").is_some_and(|v| valid_paint(v)) {
                    decls.push("stroke:none".to_string());
                }
            }
            if !decls.is_empty() {
                lines.push(format!(
                    "{indent}style {} {}",
                    ids[&child],
                    decls.join(",")
                ));
            }
            self.emit_styles(child, lines, depth + 1, ids);
        }
    }
}

fn glob_key(key: &Key) -> bool {
    key.raw.chars().any(|c| matches!(c, '*' | '?' | '&' | '!'))
}

fn parse_class_names(value: &str) -> Vec<String> {
    value
        .chars()
        .filter(|&c| c != '[' && c != ']')
        .collect::<String>()
        .split(|c: char| c == ';' || c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn value_text(token: &Token) -> String {
    match token.kind {
        TokKind::Str => token.value.clone(),
        TokKind::LBrace => "{".to_string(),
        TokKind::RBrace => "}".to_string(),
        _ => token.value.clone(),
    }
}

fn direction_code(direction: Option<&str>) -> &'static str {
    match direction {
        Some("right") | Some("LR") => "LR",
        Some("left") | Some("RL") => "RL",
        Some("up") | Some("BT") => "BT",
        _ => "TB",
    }
}

fn sequence_arrow(op: &str) -> &'static str {
    match op {
        "<-" => "->>",
        "--" => "-->>",
        "<->" => "<<->>",
        _ => "->>",
    }
}

fn sequence_label(label: &str) -> String {
    label
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

fn escape_label(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "<br/>")
        .replace('"', "&quot;")
}

fn paint_value(value: &str) -> String {
    value.trim().to_string()
}

fn valid_paint(value: &str) -> bool {
    let v = paint_value(value);
    if v.is_empty() {
        return false;
    }
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    for prefix in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if let Some(inner) = v.strip_prefix(prefix).and_then(|s| s.strip_suffix(')')) {
            return !inner.chars().any(|c| {
                matches!(c, '(' | ')' | '"' | '\'' | '<' | '>' | '{' | '}' | '|' | ';')
            });
        }
    }
    let mut chars = v.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '-')
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"direction: right

classes: {
  focal: {
    style.fill: "#fdf1ed"
    style.stroke: "#bf4520"
  }
}

user: "Shopper" {shape: person}

core: "Core platform" {
  gateway: "API gateway"
  orders: "Order service" {class: focal}
  orders_db: "Orders DB" {shape: cylinder}

  gateway -> orders: "POST /orders"
  orders -> orders_db: "write"
}

user -> core.gateway: "HTTPS"
"##;

    #[test]
    fn translates_sample() {
        assert_eq!(
            translate(SAMPLE).unwrap(),
            "flowchart LR\n  user([\"Shopper\"])\n  subgraph core[Core platform]\n    core_gateway[\"API gateway\"]\n    core_orders[\"Order service\"]\n    core_orders_db[(\"Orders DB\")]\n  end\n  core_gateway -->|POST /orders| core_orders\n  core_orders -->|write| core_orders_db\n  user -->|HTTPS| core_gateway\n    style core_orders fill:#fdf1ed,stroke:#bf4520\n"
        );
    }

    #[test]
    fn renders_sample_to_svg() {
        let svg = render(SAMPLE).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Shopper"));
        assert!(svg.contains("Core platform"));
        assert!(svg.contains("API gateway"));
    }

    #[test]
    fn quoted_keys_shapes_and_arrows() {
        let source = r##""api.v2": "API v2" {shape: cylinder}
db: "Database" {shape: cylinder}
a: {shape: diamond}
b: {shape: circle}
c: {shape: hexagon}
"api.v2" -> db: queries
a <-> b
b -- c
"##;
        let out = translate(source).unwrap();
        assert!(out.contains("api_v2[(\"API v2\")]"));
        assert!(out.contains("a{\"a\"}"));
        assert!(out.contains("b((\"b\"))"));
        assert!(out.contains("c{{\"c\"}}"));
        assert!(out.contains("api_v2 -->|queries| db"));
        assert!(out.contains("a <--> b"));
        assert!(out.contains("b --- c"));
    }

    #[test]
    fn sql_table_fields_become_label_lines() {
        let source = "users: {\n  shape: sql_table\n  id: int\n  name: varchar\n}\nusers -> orders: has\n";
        let out = translate(source).unwrap();
        assert!(out.contains("users[\"users<br/>id int<br/>name varchar\"]"));
    }

    #[test]
    fn sequence_layout_translates_to_sequence_diagram() {
        let source = "layout: sequence\nAlice: \"Alice\"\nBob: \"Bob\"\nAlice -> Bob: Hello\nBob -> Alice: Hi\n";
        let out = translate(source).unwrap();
        assert!(out.starts_with("sequenceDiagram\nautonumber"));
        assert!(out.contains("Alice->>Bob: Hello"));
        let svg = render(source).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Alice"));
    }

    #[test]
    fn d2_config_title_and_description_are_accessible() {
        let source = "vars: {\n  d2-config: {\n    title: \"Checkout flow\"\n    description: \"A shopper pays.\"\n  }\n}\na: \"A\"\nb: \"B\"\na -> b\n";
        let out = translate(source).unwrap();
        assert!(out.contains("accTitle: Checkout flow"));
        assert!(out.contains("accDescr: A shopper pays."));
        let svg = render(source).unwrap();
        assert!(svg.contains("Checkout flow"));
        assert!(svg.contains("A shopper pays."));
    }

    #[test]
    fn validates_css_color_paints() {
        let source = r##"direction: right
a: "A" {style.fill: "rgb(1, 2, 3)"}
b: "B" {style.fill: "rgba(1,2,3,0.5)"}
c: "C" {style.fill: "hsl(120, 50%, 50%)"}
d: "D" {style.fill: "hsla(120,50%,50%,0.5)"}
e: "E" {style.fill: "#abcd"}
f: "F" {style.fill: "#12345678"}
g: "G" {style.fill: "#12345"}
h: "H" {style.fill: "rgb(1;2)"}
i: "I" {style.fill: "rgb(1,2,3) bad"}
"##;
        let out = translate(source).unwrap();
        assert!(out.contains("style a fill:rgb(1, 2, 3)"));
        assert!(out.contains("style b fill:rgba(1,2,3,0.5)"));
        assert!(out.contains("style c fill:hsl(120, 50%, 50%)"));
        assert!(out.contains("style d fill:hsla(120,50%,50%,0.5)"));
        assert!(out.contains("style e fill:#abcd"));
        assert!(out.contains("style f fill:#12345678"));
        assert!(!out.contains("style g"));
        assert!(!out.contains("style h"));
        assert!(!out.contains("style i"));
    }

    #[test]
    fn rejects_non_d2_sources() {
        assert!(render("flowchart TD\n  A --> B\n").is_err());
        for fragment in [
            "A -->|label text| B\nA -- label text --> B",
            "source - relationship_type -> target",
            "bit_start-bit_end: \"Field Label\"",
        ] {
            assert!(!claims(fragment), "unexpectedly claimed: {fragment}");
        }
        let err = render("flowchart TD\n  A --> B\n").unwrap_err();
        assert!(err.to_string().contains("Source must start with a D2 declaration"));
    }
}
