//! Structurizr C4 model DSL input. Parses the workspace/model/views subset
//! and renders each selected view through the deterministic C4 engine.

use crate::Error;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

fn fail(message: impl Into<String>, line: usize) -> Error {
    Error::Parse {
        class: "ParseError".into(),
        message: format!("structurizr: {}", message.into()),
        line,
        col: 0,
    }
}

fn claim_re() -> &'static regex::Regex {
    static CELL: OnceLock<regex::Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        regex::Regex::new(
            r#"(?s)\A(?:(?:\s+)|(?:(?://|#)[^\n]*\n)|(?:/\*(?:[^*]|\*+[^*/])*\*+/)|(?:![^\n]*\n))*(?:\x{FEFF})?workspace(?:\s|\{|")"#,
        )
        .expect("structurizr claim pattern")
    })
}

/// Whether the raw source claims to be a Structurizr workspace.
pub fn claims(source: &str) -> bool {
    claim_re().is_match(source)
}

/// Render Structurizr DSL source through the C4 renderer.
pub fn render(source: &str) -> Result<String, Error> {
    if !claims(source) {
        return Err(Error::Parse {
            class: "DiagramTypeError".into(),
            message: "Unable to detect diagram type from source. Source must open with a workspace block."
                .into(),
            line: 1,
            col: 0,
        });
    }
    let translated = translate(source)?;
    let rendered = super::c4::render(&translated)?;
    Ok(crate::accessibility::apply(&rendered, &translated))
}

/// Translate Structurizr DSL source into Mermaid C4 source.
pub fn translate(source: &str) -> Result<String, Error> {
    let tokens = tokenize(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        elements: Vec::new(),
        index: HashMap::new(),
        relationships: Vec::new(),
        views: Vec::new(),
        hierarchical: false,
        scope_stack: Vec::new(),
        workspace_name: String::new(),
        workspace_description: String::new(),
    };
    parser.parse_document()?;
    parser.render_view()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Word,
    Str,
    Colon,
    LBrace,
    RBrace,
    Equals,
    Arrow,
    NoArrow,
    Newline,
}

#[derive(Clone)]
struct Token {
    kind: TokKind,
    value: String,
    line: usize,
}

fn tokenize(text: &str) -> Result<Vec<Token>, Error> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut line_start = true;
    let len = chars.len();
    while i < len {
        let ch = chars[i];
        if ch == '\u{FEFF}' && i == 0 {
            i += 1;
        } else if ch == '\n' {
            tokens.push(Token { kind: TokKind::Newline, value: String::new(), line });
            line += 1;
            i += 1;
            line_start = true;
        } else if matches!(ch, ' ' | '\t' | '\u{0c}' | '\u{0b}') {
            i += 1;
        } else if line_start && (ch == '#' || (ch == '/' && chars.get(i + 1) == Some(&'/'))) {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && chars.get(i + 1) == Some(&'*') {
            let mut j = i + 2;
            let mut closed = false;
            while j + 1 < len {
                if chars[j] == '*' && chars[j + 1] == '/' {
                    closed = true;
                    break;
                }
                if chars[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            if !closed {
                return Err(fail("unterminated block comment", line));
            }
            i = j + 2;
        } else if ch == '/' && chars.get(i + 1) == Some(&'/') {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '"' {
            let start_line = line;
            i += 1;
            let mut value = String::new();
            let mut closed = false;
            while i < len {
                let c = chars[i];
                if c == '\\' {
                    let nxt = chars.get(i + 1).copied().unwrap_or('\\');
                    match nxt {
                        'n' => value.push('\n'),
                        't' => value.push('\t'),
                        'r' => value.push('\r'),
                        '"' | '\\' => value.push(nxt),
                        other => {
                            value.push('\\');
                            value.push(other);
                        }
                    }
                    i += 2;
                } else if c == '"' {
                    closed = true;
                    i += 1;
                    break;
                } else {
                    if c == '\n' {
                        line += 1;
                    }
                    value.push(c);
                    i += 1;
                }
            }
            if !closed {
                return Err(fail("unterminated string", start_line));
            }
            tokens.push(Token { kind: TokKind::Str, value, line: start_line });
            line_start = false;
        } else if ch == '{' || ch == '}' || ch == '=' {
            let kind = match ch {
                '{' => TokKind::LBrace,
                '}' => TokKind::RBrace,
                _ => TokKind::Equals,
            };
            tokens.push(Token { kind, value: ch.to_string(), line });
            i += 1;
            line_start = false;
        } else if ch == '-' && chars.get(i + 1) == Some(&'>') {
            tokens.push(Token { kind: TokKind::Arrow, value: "->".into(), line });
            i += 2;
            line_start = false;
        } else if ch == '-' && chars.get(i + 1) == Some(&'/') && chars.get(i + 2) == Some(&'>') {
            tokens.push(Token { kind: TokKind::NoArrow, value: "-/>".into(), line });
            i += 3;
            line_start = false;
        } else if matches!(ch, '(' | ')' | ',' | ';') {
            i += 1;
            line_start = false;
        } else {
            let start = i;
            line_start = false;
            while i < len {
                let c = chars[i];
                if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0c}' | '\u{0b}' | '{' | '}' | '=' | '"')
                {
                    break;
                }
                if c == '-' && matches!(chars.get(i + 1), Some('>') | Some('/')) {
                    break;
                }
                if c == '/' && matches!(chars.get(i + 1), Some('/') | Some('*')) {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementKind {
    Person,
    SoftwareSystem,
    Container,
    Component,
    Custom,
    Group,
    Enterprise,
    DeploymentEnvironment,
    DeploymentNode,
    InfrastructureNode,
    SoftwareSystemInstance,
    ContainerInstance,
    DeploymentGroup,
}

impl ElementKind {
    fn as_str(self) -> &'static str {
        match self {
            ElementKind::Person => "person",
            ElementKind::SoftwareSystem => "software_system",
            ElementKind::Container => "container",
            ElementKind::Component => "component",
            ElementKind::Custom => "custom",
            ElementKind::Group => "group",
            ElementKind::Enterprise => "enterprise",
            ElementKind::DeploymentEnvironment => "deployment_environment",
            ElementKind::DeploymentNode => "deployment_node",
            ElementKind::InfrastructureNode => "infrastructure_node",
            ElementKind::SoftwareSystemInstance => "software_system_instance",
            ElementKind::ContainerInstance => "container_instance",
            ElementKind::DeploymentGroup => "deployment_group",
        }
    }

    fn from_keyword(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "person" => Some(ElementKind::Person),
            "softwaresystem" => Some(ElementKind::SoftwareSystem),
            "container" => Some(ElementKind::Container),
            "component" => Some(ElementKind::Component),
            "element" => Some(ElementKind::Custom),
            "group" => Some(ElementKind::Group),
            "enterprise" => Some(ElementKind::Enterprise),
            "deploymentenvironment" => Some(ElementKind::DeploymentEnvironment),
            "deploymentnode" => Some(ElementKind::DeploymentNode),
            "infrastructurenode" => Some(ElementKind::InfrastructureNode),
            "softwaresysteminstance" => Some(ElementKind::SoftwareSystemInstance),
            "containerinstance" => Some(ElementKind::ContainerInstance),
            "deploymentgroup" => Some(ElementKind::DeploymentGroup),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewKind {
    SystemLandscape,
    SystemContext,
    Container,
    Component,
    Dynamic,
    Deployment,
    Filtered,
    Image,
    Custom,
}

impl ViewKind {
    fn from_keyword(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "systemlandscape" => Some(ViewKind::SystemLandscape),
            "systemcontext" => Some(ViewKind::SystemContext),
            "container" => Some(ViewKind::Container),
            "component" => Some(ViewKind::Component),
            "dynamic" => Some(ViewKind::Dynamic),
            "deployment" => Some(ViewKind::Deployment),
            "filtered" => Some(ViewKind::Filtered),
            "image" => Some(ViewKind::Image),
            "custom" => Some(ViewKind::Custom),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Element {
    key: String,
    local_id: String,
    kind: ElementKind,
    name: String,
    description: String,
    technology: String,
    tags: Vec<String>,
    parent_key: Option<String>,
    link: Option<String>,
}

#[derive(Clone)]
struct Relationship {
    key: Option<String>,
    source: String,
    target: String,
    description: String,
    technology: String,
    tags: Vec<String>,
}

#[derive(Clone)]
struct DynamicRel {
    source: String,
    target: String,
    description: String,
    technology: String,
}

#[derive(Clone)]
struct ViewSpec {
    kind: ViewKind,
    scope: Option<String>,
    key: Option<String>,
    description: Option<String>,
    includes: Vec<Vec<Token>>,
    excludes: Vec<Vec<Token>>,
    dynamic: Vec<DynamicRel>,
    auto_layout: bool,
}

fn string_or_word(token: &Token) -> String {
    token.value.clone()
}

fn split_tags(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    elements: Vec<Element>,
    index: HashMap<String, usize>,
    relationships: Vec<Relationship>,
    views: Vec<ViewSpec>,
    hierarchical: bool,
    scope_stack: Vec<String>,
    workspace_name: String,
    workspace_description: String,
}

impl Parser {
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

    fn skip_newlines(&mut self) {
        while matches!(self.peek(0).map(|t| t.kind), Some(TokKind::Newline)) {
            self.advance();
        }
    }

    fn token_is(&self, kind: TokKind) -> bool {
        self.peek(0).is_some_and(|t| t.kind == kind)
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

    fn take_header_tokens(&mut self) -> Vec<Token> {
        let mut out = Vec::new();
        while let Some(token) = self.peek(0) {
            if matches!(
                token.kind,
                TokKind::Newline | TokKind::LBrace | TokKind::RBrace
            ) {
                break;
            }
            out.push(self.advance().unwrap());
        }
        out
    }

    fn parse_document(&mut self) -> Result<(), Error> {
        self.skip_newlines();
        self.handle_leading_directives()?;
        self.skip_newlines();
        let tok = self.advance();
        match &tok {
            Some(t)
                if t.kind == TokKind::Word && t.value.eq_ignore_ascii_case("workspace") => {}
            _ => return Err(fail("expected a workspace block", tok.map(|t| t.line).unwrap_or(0))),
        }
        let header = self.take_header_tokens();
        if let Some(t) = header.first() {
            self.workspace_name = string_or_word(t);
        }
        if let Some(t) = header.get(1) {
            self.workspace_description = string_or_word(t);
        }
        self.expect(TokKind::LBrace, "{")?;
        self.parse_workspace_body()?;
        self.expect(TokKind::RBrace, "}")?;
        self.skip_newlines();
        if let Some(t) = self.peek(0) {
            return Err(fail("trailing text after workspace", t.line));
        }
        Ok(())
    }

    fn handle_leading_directives(&mut self) -> Result<(), Error> {
        while let Some(t) = self.peek(0) {
            if t.kind == TokKind::Word && t.value.starts_with('!') {
                let directive = self.advance().unwrap().value.to_ascii_lowercase();
                self.handle_directive(&directive)?;
                self.skip_newlines();
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_workspace_body(&mut self) -> Result<(), Error> {
        loop {
            self.skip_newlines();
            if self.peek(0).is_none() || self.token_is(TokKind::RBrace) {
                break;
            }
            let word = match self.peek(0) {
                Some(t) if t.kind == TokKind::Word => t.value.to_ascii_lowercase(),
                _ => {
                    self.skip_statement()?;
                    continue;
                }
            };
            match word.as_str() {
                "model" => {
                    self.advance();
                    self.expect(TokKind::LBrace, "{")?;
                    self.parse_model_body()?;
                    self.expect(TokKind::RBrace, "}")?;
                    self.skip_newlines();
                }
                "views" => {
                    self.advance();
                    self.expect(TokKind::LBrace, "{")?;
                    self.parse_views_body()?;
                    self.expect(TokKind::RBrace, "}")?;
                    self.skip_newlines();
                }
                "styles" | "configuration" | "documentation" | "decisions" | "properties"
                | "themes" | "theme" => {
                    self.advance();
                    self.skip_statement()?;
                }
                _ if word.starts_with('!') => {
                    self.advance();
                    self.handle_directive(&word)?;
                }
                _ => self.skip_statement()?,
            }
        }
        Ok(())
    }

    fn parse_model_body(&mut self) -> Result<(), Error> {
        loop {
            self.skip_newlines();
            if self.peek(0).is_none() || self.token_is(TokKind::RBrace) {
                break;
            }
            self.parse_model_statement()?;
        }
        Ok(())
    }

    fn parse_model_statement(&mut self) -> Result<(), Error> {
        if let Some(t) = self.peek(0) {
            if t.kind == TokKind::Word && t.value.starts_with('!') {
                let directive = self.advance().unwrap().value.to_ascii_lowercase();
                return self.handle_directive(&directive);
            }
        }
        if self.token_is(TokKind::Arrow) {
            self.advance();
            return self.parse_relationship(None, None, false);
        }

        if let Some(first) = self.peek(0).cloned() {
            if first.kind == TokKind::Word
                && self.peek(1).is_some_and(|t| t.kind == TokKind::Equals)
            {
                let local_id = self.advance().unwrap().value;
                self.advance();
                if let Some(kw) = self.peek(0).cloned() {
                    if kw.kind == TokKind::Word {
                        if let Some(kind) = ElementKind::from_keyword(&kw.value) {
                            self.advance();
                            return self.parse_element_declaration(kind, Some(local_id));
                        }
                    }
                }
                return self.parse_relationship_expression(local_id);
            }

            if first.kind == TokKind::Word {
                if let Some(kind) = ElementKind::from_keyword(&first.value) {
                    self.advance();
                    if kind == ElementKind::Group {
                        let header = self.take_header_tokens();
                        if self.token_is(TokKind::LBrace) {
                            let element = self.build_group(None, &header);
                            let key = self.register_element(element);
                            self.expect(TokKind::LBrace, "{")?;
                            self.push_scope(key);
                            let result = self.parse_element_body();
                            self.pop_scope();
                            result?;
                            self.expect(TokKind::RBrace, "}")?;
                            self.skip_newlines();
                        } else {
                            self.apply_group_property(&header);
                            self.skip_optional_block()?;
                        }
                        return Ok(());
                    }
                    return self.parse_element_declaration(kind, None);
                }
            }

            if first.kind == TokKind::Word
                && self.inside_element()
                && PROPERTY_SETTERS.contains(&first.value.to_ascii_lowercase().as_str())
            {
                let setter = self.advance().unwrap().value.to_ascii_lowercase();
                let args = self.take_header_tokens();
                if !self.scope_stack.is_empty() {
                    self.apply_property_setter(&setter, &args);
                }
                self.skip_optional_block()?;
                return Ok(());
            }

            if first.kind == TokKind::Word && self.peek(1).is_some_and(|t| t.kind == TokKind::Arrow)
            {
                let source_ref = self.advance().unwrap().value;
                self.advance();
                return self.parse_relationship(Some(source_ref), None, false);
            }
        }
        self.skip_statement()
    }

    fn parse_element_declaration(
        &mut self,
        kind: ElementKind,
        local_id: Option<String>,
    ) -> Result<(), Error> {
        let header = self.take_header_tokens();
        let element = if kind == ElementKind::Group {
            self.build_group(local_id, &header)
        } else {
            self.build_element(kind, local_id, &header)?
        };
        let key = element.key.clone();
        self.register_element(element);
        if self.token_is(TokKind::LBrace) {
            self.advance();
            self.push_scope(key);
            let result = self.parse_element_body();
            self.pop_scope();
            result?;
            self.expect(TokKind::RBrace, "}")?;
            self.skip_newlines();
        }
        Ok(())
    }

    fn parse_element_body(&mut self) -> Result<(), Error> {
        loop {
            self.skip_newlines();
            if self.peek(0).is_none() || self.token_is(TokKind::RBrace) {
                break;
            }
            self.parse_model_statement()?;
        }
        Ok(())
    }

    fn build_group(&mut self, local_id: Option<String>, header: &[Token]) -> Element {
        let name = header.first().map(string_or_word).unwrap_or_default();
        let id = local_id.unwrap_or_else(|| self.auto_id(&name, "group"));
        let key = self.key_for(&id);
        Element {
            key,
            local_id: id,
            kind: ElementKind::Group,
            name,
            description: String::new(),
            technology: String::new(),
            tags: Vec::new(),
            parent_key: self.current_parent_key(),
            link: None,
        }
    }

    fn build_element(
        &mut self,
        kind: ElementKind,
        local_id: Option<String>,
        header: &[Token],
    ) -> Result<Element, Error> {
        if matches!(
            kind,
            ElementKind::SoftwareSystemInstance | ElementKind::ContainerInstance
        ) {
            let ref_name = header.first().map(string_or_word).unwrap_or_default();
            let target = self.resolve_element(&ref_name);
            let name = target
                .map(|idx| self.elements[idx].name.clone())
                .unwrap_or_else(|| ref_name.clone());
            let id = local_id.unwrap_or_else(|| self.auto_id(&name, kind.as_str()));
            let tags: Vec<String> = header
                .iter()
                .skip(1)
                .flat_map(|t| split_tags(&string_or_word(t)))
                .collect();
            let key = self.key_for(&id);
            return Ok(Element {
                key,
                local_id: id,
                kind,
                name,
                description: String::new(),
                technology: String::new(),
                tags,
                parent_key: self.current_parent_key(),
                link: None,
            });
        }
        let strings: Vec<String> = header.iter().map(string_or_word).collect();
        let name = strings.first().cloned().unwrap_or_default();
        let description = strings.get(1).cloned().unwrap_or_default();
        let mut technology = String::new();
        let mut tags: Vec<String> = Vec::new();
        match kind {
            ElementKind::Person | ElementKind::SoftwareSystem | ElementKind::Custom => {
                if strings.len() > 2 {
                    tags = strings[2..].to_vec();
                }
            }
            ElementKind::Container
            | ElementKind::Component
            | ElementKind::DeploymentNode
            | ElementKind::InfrastructureNode => {
                technology = strings.get(2).cloned().unwrap_or_default();
                if strings.len() > 3 {
                    tags = strings[3..].to_vec();
                }
            }
            ElementKind::Enterprise
            | ElementKind::DeploymentEnvironment
            | ElementKind::DeploymentGroup => {
                if strings.len() > 1 {
                    tags = strings[1..].to_vec();
                }
            }
            _ => {}
        }
        let id = local_id.unwrap_or_else(|| self.auto_id(&name, kind.as_str()));
        let key = self.key_for(&id);
        Ok(Element {
            key,
            local_id: id,
            kind,
            name,
            description,
            technology,
            tags: tags.iter().flat_map(|t| split_tags(t)).collect(),
            parent_key: self.current_parent_key(),
            link: None,
        })
    }

    fn register_element(&mut self, element: Element) -> String {
        let key = element.key.clone();
        let idx = self.elements.len();
        self.elements.push(element);
        self.index.insert(key.clone(), idx);
        key
    }

    fn auto_id(&self, name: &str, fallback: &str) -> String {
        let mut slug = String::new();
        let mut last_underscore = false;
        for c in name.to_lowercase().chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                slug.push(c);
                last_underscore = false;
            } else if !last_underscore && !slug.is_empty() {
                slug.push('_');
                last_underscore = true;
            }
        }
        while slug.ends_with('_') {
            slug.pop();
        }
        let slug = if slug.is_empty() {
            fallback.to_string()
        } else {
            slug
        };
        let mut candidate = slug.clone();
        let mut n = 2;
        while self.index.contains_key(&self.key_for(&candidate)) {
            candidate = format!("{slug}_{n}");
            n += 1;
        }
        candidate
    }

    fn key_for(&self, local_id: &str) -> String {
        match (self.hierarchical, self.scope_stack.last()) {
            (true, Some(parent)) => format!("{parent}.{local_id}"),
            _ => local_id.to_string(),
        }
    }

    fn current_parent_key(&self) -> Option<String> {
        self.scope_stack.last().cloned()
    }

    fn push_scope(&mut self, key: String) {
        self.scope_stack.push(key);
    }

    fn pop_scope(&mut self) {
        self.scope_stack.pop();
    }

    fn inside_element(&self) -> bool {
        self.scope_stack.iter().any(|key| {
            self.index
                .get(key)
                .is_some_and(|&idx| self.elements[idx].kind != ElementKind::Group)
        })
    }

    fn resolve_element(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        if name == "this" {
            return self
                .scope_stack
                .last()
                .and_then(|key| self.index.get(key).copied());
        }
        if let Some(idx) = self.index.get(name) {
            return Some(*idx);
        }
        for scope in self.scope_stack.iter().rev() {
            let candidate = format!("{scope}.{name}");
            if let Some(idx) = self.index.get(&candidate) {
                return Some(*idx);
            }
        }
        let suffix = format!(".{name}");
        let matches: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.local_id == name || e.key == name || e.key.ends_with(&suffix))
            .map(|(i, _)| i)
            .collect();
        if matches.len() == 1 {
            Some(matches[0])
        } else {
            None
        }
    }

    fn nearest_real_element(&self) -> Option<usize> {
        for key in self.scope_stack.iter().rev() {
            if let Some(&idx) = self.index.get(key) {
                if matches!(
                    self.elements[idx].kind,
                    ElementKind::Person
                        | ElementKind::SoftwareSystem
                        | ElementKind::Container
                        | ElementKind::Component
                        | ElementKind::Custom
                        | ElementKind::DeploymentNode
                        | ElementKind::InfrastructureNode
                ) {
                    return Some(idx);
                }
            }
        }
        None
    }

    fn apply_property_setter(&mut self, setter: &str, args: &[Token]) {
        let Some(idx) = self.nearest_real_element() else {
            return;
        };
        let values: Vec<String> = args.iter().map(string_or_word).collect();
        match setter {
            "name" => self.elements[idx].name = values.first().cloned().unwrap_or_default(),
            "description" => {
                self.elements[idx].description = values.first().cloned().unwrap_or_default();
            }
            "technology" => {
                self.elements[idx].technology = values.first().cloned().unwrap_or_default();
            }
            "tag" | "tags" => {
                let extra: Vec<String> = values.iter().flat_map(|v| split_tags(v)).collect();
                self.elements[idx].tags.extend(extra);
            }
            "url" => self.elements[idx].link = values.first().cloned(),
            _ => {}
        }
    }

    fn apply_group_property(&mut self, args: &[Token]) {
        let Some(idx) = self.nearest_real_element() else {
            return;
        };
        let name = args.first().map(string_or_word).unwrap_or_default();
        let tag = format!("Group:{name}");
        if !self.elements[idx].tags.contains(&tag) {
            self.elements[idx].tags.push(tag);
        }
    }

    fn parse_relationship_expression(&mut self, rel_id: String) -> Result<(), Error> {
        let line = self.line_of(0);
        let Some(source) = self.peek(0).cloned() else {
            return Err(fail("expected relationship source", line));
        };
        if !matches!(source.kind, TokKind::Word | TokKind::Str) {
            return Err(fail("expected relationship source", line));
        }
        self.advance();
        let Some(arrow) = self.peek(0).cloned() else {
            return Err(fail("expected -> in relationship", self.line_of(0)));
        };
        if !matches!(arrow.kind, TokKind::Arrow | TokKind::NoArrow) {
            return Err(fail("expected -> in relationship", arrow.line));
        }
        self.advance();
        self.parse_relationship(
            Some(source.value),
            Some(rel_id),
            arrow.kind == TokKind::NoArrow,
        )
    }

    fn parse_relationship(
        &mut self,
        source_ref: Option<String>,
        rel_id: Option<String>,
        no_arrow: bool,
    ) -> Result<(), Error> {
        let source = match &source_ref {
            None => self.nearest_real_element(),
            Some(name) => self.resolve_element(name),
        };
        let line = self.line_of(0);
        let Some(target_token) = self.peek(0).cloned() else {
            return Err(fail("expected relationship target", line));
        };
        if !matches!(target_token.kind, TokKind::Word | TokKind::Str) {
            return Err(fail("expected relationship target", line));
        }
        self.advance();
        let target = if target_token.value == "this" {
            self.nearest_real_element()
        } else {
            self.resolve_element(&target_token.value)
        };
        let args = self.take_header_tokens();
        self.skip_optional_block()?;
        if no_arrow {
            return Ok(());
        }
        let (Some(source), Some(target)) = (source, target) else {
            return Ok(());
        };
        let strings: Vec<String> = args.iter().map(string_or_word).collect();
        let tags: Vec<String> = strings
            .iter()
            .skip(2)
            .flat_map(|t| split_tags(t))
            .collect();
        self.relationships.push(Relationship {
            key: rel_id,
            source: self.elements[source].key.clone(),
            target: self.elements[target].key.clone(),
            description: strings.first().cloned().unwrap_or_default(),
            technology: strings.get(1).cloned().unwrap_or_default(),
            tags,
        });
        Ok(())
    }

    fn parse_views_body(&mut self) -> Result<(), Error> {
        loop {
            self.skip_newlines();
            if self.peek(0).is_none() || self.token_is(TokKind::RBrace) {
                break;
            }
            let token = self.peek(0).cloned().unwrap();
            if token.kind == TokKind::Word {
                if let Some(kind) = ViewKind::from_keyword(&token.value) {
                    self.advance();
                    self.parse_view(kind)?;
                    continue;
                }
                let lower = token.value.to_ascii_lowercase();
                if matches!(lower.as_str(), "styles" | "theme" | "themes") {
                    self.advance();
                    self.skip_statement()?;
                    continue;
                }
                if lower.starts_with('!') {
                    self.advance();
                    self.handle_directive(&lower)?;
                    continue;
                }
            }
            self.skip_statement()?;
        }
        Ok(())
    }

    fn parse_view(&mut self, kind: ViewKind) -> Result<(), Error> {
        let header = self.take_header_tokens();
        let mut scope: Option<String> = None;
        let mut key: Option<String> = None;
        let mut description: Option<String> = None;
        let mut remaining = header.as_slice();
        match kind {
            ViewKind::SystemContext
            | ViewKind::Container
            | ViewKind::Component
            | ViewKind::Dynamic => {
                if let Some(t) = remaining.first() {
                    if t.kind == TokKind::Word {
                        scope = Some(t.value.clone());
                    }
                    remaining = &remaining[1..];
                }
                if let Some(t) = remaining.first() {
                    key = Some(string_or_word(t));
                    remaining = &remaining[1..];
                }
                if let Some(t) = remaining.first() {
                    description = Some(string_or_word(t));
                }
            }
            ViewKind::Deployment => {
                if let Some(t) = remaining.first() {
                    scope = Some(string_or_word(t));
                    remaining = &remaining[1..];
                }
                if let Some(t) = remaining.first() {
                    remaining = &remaining[1..]; // environment
                }
                if let Some(t) = remaining.first() {
                    key = Some(string_or_word(t));
                    remaining = &remaining[1..];
                }
                if let Some(t) = remaining.first() {
                    description = Some(string_or_word(t));
                }
            }
            ViewKind::SystemLandscape => {
                if let Some(t) = remaining.first() {
                    key = Some(string_or_word(t));
                    remaining = &remaining[1..];
                }
                if let Some(t) = remaining.first() {
                    description = Some(string_or_word(t));
                }
            }
            ViewKind::Filtered => {}
            ViewKind::Image | ViewKind::Custom => {}
        }
        let mut view = ViewSpec {
            kind,
            scope,
            key,
            description,
            includes: Vec::new(),
            excludes: Vec::new(),
            dynamic: Vec::new(),
            auto_layout: false,
        };
        self.parse_view_block(&mut view)?;
        self.views.push(view);
        Ok(())
    }

    fn parse_view_block(&mut self, view: &mut ViewSpec) -> Result<(), Error> {
        self.expect(TokKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if self.peek(0).is_none() || self.token_is(TokKind::RBrace) {
                break;
            }
            let token = self.peek(0).cloned().unwrap();
            let word = if token.kind == TokKind::Word {
                token.value.to_ascii_lowercase()
            } else {
                String::new()
            };
            match word.as_str() {
                "include" => {
                    self.advance();
                    view.includes.push(self.take_header_tokens());
                }
                "exclude" => {
                    self.advance();
                    view.excludes.push(self.take_header_tokens());
                }
                "autolayout" => {
                    self.advance();
                    view.auto_layout = true;
                    self.take_header_tokens();
                }
                "title" | "description" => {
                    self.advance();
                    self.take_header_tokens();
                }
                "styles" | "properties" => {
                    self.advance();
                    self.skip_statement()?;
                }
                "animation" | "animationstep" | "render" | "default" | "theme" | "themes" => {
                    self.advance();
                    self.skip_statement()?;
                }
                _ => {
                    if token.kind == TokKind::Arrow {
                        self.advance();
                        self.parse_dynamic_relationship(view, None)?;
                    } else if token.kind == TokKind::Word
                        && self.peek(1).is_some_and(|t| t.kind == TokKind::Arrow)
                    {
                        let source = self.advance().unwrap().value;
                        self.advance();
                        self.parse_dynamic_relationship(view, Some(source))?;
                    } else {
                        self.skip_statement()?;
                    }
                }
            }
        }
        self.expect(TokKind::RBrace, "}")?;
        Ok(())
    }

    fn parse_dynamic_relationship(
        &mut self,
        view: &mut ViewSpec,
        source_ref: Option<String>,
    ) -> Result<(), Error> {
        let line = self.line_of(0);
        let Some(target_token) = self.advance() else {
            return Err(fail("expected relationship target", line));
        };
        let args = self.take_header_tokens();
        let source = match source_ref {
            None => self.nearest_real_element(),
            Some(name) => self.resolve_element(&name),
        };
        let target = if target_token.value == "this" {
            self.nearest_real_element()
        } else {
            self.resolve_element(&target_token.value)
        };
        let strings: Vec<String> = args.iter().map(string_or_word).collect();
        if let (Some(source), Some(target)) = (source, target) {
            view.dynamic.push(DynamicRel {
                source: self.elements[source].key.clone(),
                target: self.elements[target].key.clone(),
                description: strings.first().cloned().unwrap_or_default(),
                technology: strings.get(1).cloned().unwrap_or_default(),
            });
        }
        self.skip_optional_block()?;
        Ok(())
    }

    fn handle_directive(&mut self, directive: &str) -> Result<(), Error> {
        let rest = self.take_header_tokens();
        match directive {
            "!identifiers" => {
                self.hierarchical = rest
                    .first()
                    .is_some_and(|t| t.value.eq_ignore_ascii_case("hierarchical"));
            }
            "!impliedrelationships" | "!docs" | "!adrs" | "!decisions" => {}
            "!const" | "!constant" | "!var" => {}
            "!components" => {
                if self.token_is(TokKind::LBrace) {
                    self.advance();
                    self.skip_balanced_block();
                }
            }
            "!include" | "!script" | "!plugin" | "!element" | "!elements" | "!relationship"
            | "!relationships" => {
                return Err(fail(
                    format!("directive {directive} is not supported"),
                    self.line_of(0),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn skip_statement(&mut self) -> Result<(), Error> {
        loop {
            let Some(token) = self.peek(0).cloned() else {
                break;
            };
            match token.kind {
                TokKind::Newline => {
                    self.advance();
                    break;
                }
                TokKind::RBrace => break,
                TokKind::LBrace => {
                    self.advance();
                    self.skip_balanced_block();
                    break;
                }
                _ => {
                    self.advance();
                }
            }
        }
        Ok(())
    }

    fn skip_optional_block(&mut self) -> Result<(), Error> {
        if self.token_is(TokKind::LBrace) {
            self.advance();
            self.skip_balanced_block();
            self.skip_newlines();
        }
        Ok(())
    }

    fn skip_balanced_block(&mut self) {
        let mut depth = 1;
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
        self.skip_newlines();
    }

    // --- visibility and view rendering ----------------------------------

    fn renderable_view(&self) -> ViewSpec {
        for view in &self.views {
            if matches!(
                view.kind,
                ViewKind::SystemLandscape
                    | ViewKind::SystemContext
                    | ViewKind::Container
                    | ViewKind::Component
                    | ViewKind::Dynamic
            ) {
                return view.clone();
            }
        }
        ViewSpec {
            kind: ViewKind::SystemLandscape,
            scope: None,
            key: None,
            description: None,
            includes: Vec::new(),
            excludes: Vec::new(),
            dynamic: Vec::new(),
            auto_layout: false,
        }
    }

    fn render_view(&mut self) -> Result<String, Error> {
        let view = self.renderable_view();
        let mut lines: Vec<String> = Vec::new();
        let header = match view.kind {
            ViewKind::SystemLandscape | ViewKind::SystemContext => "C4Context",
            ViewKind::Container => "C4Container",
            ViewKind::Component => "C4Component",
            ViewKind::Dynamic => "C4Dynamic",
            ViewKind::Deployment => "C4Deployment",
            _ => "C4Context",
        };
        lines.push(header.to_string());
        let title = self.view_title(&view);
        if !title.is_empty() {
            lines.push(format!("title {title}"));
        }
        let visible = self.visible_keys(&view);
        let ordered = self.ordered_visible(&view, &visible);
        let mut alias_keys = ordered.clone();
        alias_keys.extend(self.boundary_elements(&view));
        let aliases = self.alias_map(&alias_keys);
        let tree = self.build_boundary_tree(&view, &ordered);
        self.emit_elements_and_boundaries(&mut lines, &tree, 0, &aliases);
        if view.kind == ViewKind::Dynamic && !view.dynamic.is_empty() {
            for rel in &view.dynamic {
                if let (Some(src), Some(dst)) = (aliases.get(&rel.source), aliases.get(&rel.target)) {
                    lines.push(format!(
                        "Rel({}, {}, {}, {})",
                        src,
                        dst,
                        mermaid_string(&rel.description),
                        mermaid_string(&rel.technology)
                    ));
                }
            }
        } else {
            for rel in &self.relationships {
                if !visible.contains(&rel.source) || !visible.contains(&rel.target) {
                    continue;
                }
                if let (Some(src), Some(dst)) = (aliases.get(&rel.source), aliases.get(&rel.target)) {
                    lines.push(format!(
                        "Rel({}, {}, {}, {})",
                        src,
                        dst,
                        mermaid_string(&rel.description),
                        mermaid_string(&rel.technology)
                    ));
                }
            }
        }
        Ok(format!("{}\n", lines.join("\n")))
    }

    fn view_title(&self, view: &ViewSpec) -> String {
        if let Some(desc) = &view.description {
            if !desc.is_empty() {
                return clean_title(desc);
            }
        }
        if !self.workspace_name.is_empty() {
            return clean_title(&self.workspace_name);
        }
        "Structurizr diagram".to_string()
    }

    fn visible_keys(&self, view: &ViewSpec) -> HashSet<String> {
        let mut visible: HashSet<String> = HashSet::new();
        let default = self.default_elements(view, true);
        for tokens in &view.includes {
            for token in tokens {
                let ref_name = string_or_word(token);
                if ref_name == "*" {
                    visible.extend(default.iter().cloned());
                } else if ref_name == "*?" {
                    visible.extend(self.default_elements(view, false));
                } else if let Some(kind) = ref_name.strip_prefix("element==") {
                    visible.extend(self.elements_of_type(kind));
                } else if let Some(tag) = ref_name.strip_prefix("tag==") {
                    for e in &self.elements {
                        if e.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                            visible.insert(e.key.clone());
                        }
                    }
                } else if let Some(idx) = self.resolve_element(&ref_name) {
                    visible.extend(self.expand_reference(idx));
                }
            }
        }
        if view.includes.is_empty() {
            visible.extend(default);
        }
        for tokens in &view.excludes {
            for token in tokens {
                let ref_name = string_or_word(token);
                if ref_name == "*" {
                    visible.clear();
                    continue;
                }
                if let Some(idx) = self.resolve_element(&ref_name) {
                    self.remove_reference(&mut visible, idx);
                }
            }
        }
        visible
    }

    fn expand_reference(&self, idx: usize) -> Vec<String> {
        let target = &self.elements[idx];
        let mut keys = vec![target.key.clone()];
        if matches!(target.kind, ElementKind::Group | ElementKind::Enterprise) {
            for (i, e) in self.elements.iter().enumerate() {
                if i != idx
                    && self.renderable_element(e)
                    && self.ancestor_keys(i).contains(&target.key)
                {
                    keys.push(e.key.clone());
                }
            }
        }
        keys
    }

    fn remove_reference(&self, visible: &mut HashSet<String>, idx: usize) {
        let target = &self.elements[idx];
        if matches!(target.kind, ElementKind::Group | ElementKind::Enterprise) {
            let keys: Vec<String> = self
                .elements
                .iter()
                .enumerate()
                .filter(|(i, _)| self.ancestor_keys(*i).contains(&target.key))
                .map(|(_, e)| e.key.clone())
                .collect();
            for key in keys {
                visible.remove(&key);
            }
        } else {
            visible.remove(&target.key);
        }
    }

    fn elements_of_type(&self, kind: &str) -> Vec<String> {
        let wanted = match kind.to_ascii_lowercase().as_str() {
            "person" => ElementKind::Person,
            "softwaresystem" => ElementKind::SoftwareSystem,
            "container" => ElementKind::Container,
            "component" => ElementKind::Component,
            "custom" => ElementKind::Custom,
            _ => return Vec::new(),
        };
        self.elements
            .iter()
            .filter(|e| e.kind == wanted)
            .map(|e| e.key.clone())
            .collect()
    }

    fn default_elements(&self, view: &ViewSpec, greedy: bool) -> HashSet<String> {
        let mut keys = HashSet::new();
        match view.kind {
            ViewKind::SystemLandscape => {
                for e in &self.elements {
                    if matches!(
                        e.kind,
                        ElementKind::Person | ElementKind::SoftwareSystem | ElementKind::Custom
                    ) {
                        keys.insert(e.key.clone());
                    }
                }
            }
            ViewKind::SystemContext => {
                if let Some(scope_ref) = &view.scope {
                    if let Some(scope) = self.resolve_element(scope_ref) {
                        keys.insert(self.elements[scope].key.clone());
                        keys.extend(self.neighbour_keys(
                            scope,
                            &[
                                ElementKind::Person,
                                ElementKind::SoftwareSystem,
                                ElementKind::Custom,
                            ],
                        ));
                    }
                }
            }
            ViewKind::Container => {
                if let Some(scope_ref) = &view.scope {
                    if let Some(scope) = self.resolve_element(scope_ref) {
                        let scope_key = self.elements[scope].key.clone();
                        for (i, e) in self.elements.iter().enumerate() {
                            if e.kind == ElementKind::Container
                                && self.ancestor_keys(i).contains(&scope_key)
                            {
                                keys.insert(e.key.clone());
                            }
                        }
                        if greedy {
                            let snapshot: Vec<String> = keys.iter().cloned().collect();
                            for key in snapshot {
                                if let Some(&idx) = self.index.get(&key) {
                                    keys.extend(self.neighbour_keys(
                                        idx,
                                        &[
                                            ElementKind::Person,
                                            ElementKind::SoftwareSystem,
                                            ElementKind::Container,
                                            ElementKind::Custom,
                                        ],
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            ViewKind::Component => {
                if let Some(scope_ref) = &view.scope {
                    if let Some(scope) = self.resolve_element(scope_ref) {
                        let scope_key = self.elements[scope].key.clone();
                        for (i, e) in self.elements.iter().enumerate() {
                            if e.kind == ElementKind::Component
                                && self.ancestor_keys(i).contains(&scope_key)
                            {
                                keys.insert(e.key.clone());
                            }
                        }
                        if greedy {
                            let snapshot: Vec<String> = keys.iter().cloned().collect();
                            for key in snapshot {
                                if let Some(&idx) = self.index.get(&key) {
                                    keys.extend(self.neighbour_keys(
                                        idx,
                                        &[
                                            ElementKind::Person,
                                            ElementKind::SoftwareSystem,
                                            ElementKind::Container,
                                            ElementKind::Component,
                                            ElementKind::Custom,
                                        ],
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            ViewKind::Dynamic => {
                if let Some(scope_ref) = &view.scope {
                    if let Some(scope) = self.resolve_element(scope_ref) {
                        keys.insert(self.elements[scope].key.clone());
                        keys.extend(self.neighbour_keys(
                            scope,
                            &[
                                ElementKind::Person,
                                ElementKind::SoftwareSystem,
                                ElementKind::Container,
                                ElementKind::Component,
                                ElementKind::Custom,
                            ],
                        ));
                    }
                }
                for rel in &view.dynamic {
                    keys.insert(rel.source.clone());
                    keys.insert(rel.target.clone());
                }
            }
            _ => {}
        }
        keys
    }

    fn neighbour_keys(&self, idx: usize, kinds: &[ElementKind]) -> HashSet<String> {
        let key = &self.elements[idx].key;
        let mut keys = HashSet::new();
        for rel in &self.relationships {
            let other = if &rel.source == key {
                Some(&rel.target)
            } else if &rel.target == key {
                Some(&rel.source)
            } else {
                None
            };
            if let Some(other_key) = other {
                if let Some(&other_idx) = self.index.get(other_key) {
                    if kinds.contains(&self.elements[other_idx].kind) {
                        keys.insert(other_key.clone());
                    }
                }
            }
        }
        keys
    }

    fn renderable_element(&self, element: &Element) -> bool {
        matches!(
            element.kind,
            ElementKind::Person
                | ElementKind::SoftwareSystem
                | ElementKind::Container
                | ElementKind::Component
                | ElementKind::Custom
        )
    }

    fn ordered_visible(&self, view: &ViewSpec, visible: &HashSet<String>) -> Vec<String> {
        self.elements
            .iter()
            .filter(|e| visible.contains(&e.key) && self.renderable_element(e) && view.kind != ViewKind::Deployment)
            .map(|e| e.key.clone())
            .collect()
    }

    fn boundary_elements(&self, view: &ViewSpec) -> Vec<String> {
        let mut keys: Vec<String> = self
            .elements
            .iter()
            .filter(|e| matches!(e.kind, ElementKind::Group | ElementKind::Enterprise))
            .map(|e| e.key.clone())
            .collect();
        if matches!(view.kind, ViewKind::Container | ViewKind::Component) {
            if let Some(scope_ref) = &view.scope {
                if let Some(scope) = self.resolve_element(scope_ref) {
                    keys.push(self.elements[scope].key.clone());
                }
            }
        }
        keys
    }

    fn ancestor_chain(&self, idx: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut current = self.elements[idx].parent_key.clone();
        while let Some(key) = current {
            if let Some(&parent_idx) = self.index.get(&key) {
                chain.push(parent_idx);
                current = self.elements[parent_idx].parent_key.clone();
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    fn ancestor_keys(&self, idx: usize) -> Vec<String> {
        self.ancestor_chain(idx)
            .into_iter()
            .map(|i| self.elements[i].key.clone())
            .collect()
    }

    fn alias_map(&self, keys: &[String]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let mut used: HashSet<String> = HashSet::new();
        for key in keys {
            let base = alias_base(key);
            let mut candidate = base.clone();
            let mut n = 2;
            while used.contains(&candidate) {
                candidate = format!("{base}_{n}");
                n += 1;
            }
            used.insert(candidate.clone());
            map.insert(key.clone(), candidate);
        }
        map
    }

    fn build_boundary_tree(&self, view: &ViewSpec, ordered: &[String]) -> BoundaryNode {
        let mut root = BoundaryNode::new();
        for key in ordered {
            let Some(&idx) = self.index.get(key) else {
                continue;
            };
            let path = self.boundary_path_for(idx, view);
            insert_boundary(&mut root, &path, key);
        }
        root
    }

    fn boundary_path_for(&self, idx: usize, view: &ViewSpec) -> Vec<BoundaryNode> {
        let ancestors = self.ancestor_chain(idx);
        let ancestor_keys: Vec<String> = ancestors
            .iter()
            .map(|&i| self.elements[i].key.clone())
            .collect();
        let mut paths = Vec::new();
        let mut scoped = false;
        if matches!(view.kind, ViewKind::Container | ViewKind::Component) {
            if let Some(scope_ref) = &view.scope {
                if let Some(scope) = self.resolve_element(scope_ref) {
                    let scope = &self.elements[scope];
                    if ancestor_keys.contains(&scope.key) {
                        paths = self.group_boundaries(&ancestors, Some(&scope.key));
                        let boundary_type = if view.kind == ViewKind::Container {
                            "System_Boundary"
                        } else {
                            "Boundary"
                        };
                        paths.insert(
                            0,
                            BoundaryNode::boundary(&scope.key, &scope.name, boundary_type),
                        );
                        scoped = true;
                    }
                }
            }
        }
        if !scoped {
            paths = self.group_boundaries(&ancestors, None);
        }
        paths
    }

    fn group_boundaries(&self, ancestors: &[usize], stop_key: Option<&str>) -> Vec<BoundaryNode> {
        let scoped: &[usize] = match stop_key {
            Some(stop) => match ancestors.iter().position(|&i| self.elements[i].key == stop) {
                Some(pos) => &ancestors[(pos + 1)..],
                None => &[],
            },
            None => ancestors,
        };
        let mut result = Vec::new();
        for &idx in scoped {
            let e = &self.elements[idx];
            match e.kind {
                ElementKind::Group => {
                    result.push(BoundaryNode::boundary(&e.key, &e.name, "Boundary"));
                }
                ElementKind::Enterprise => {
                    result.push(BoundaryNode::boundary(
                        &e.key,
                        &e.name,
                        "Enterprise_Boundary",
                    ));
                }
                _ => {}
            }
        }
        result
    }

    fn emit_elements_and_boundaries(
        &self,
        lines: &mut Vec<String>,
        node: &BoundaryNode,
        depth: usize,
        aliases: &HashMap<String, String>,
    ) {
        let indent = "  ".repeat(depth);
        for key in &node.elements {
            if let Some(&idx) = self.index.get(key) {
                if let Some(statement) = self.element_statement(&self.elements[idx], aliases) {
                    lines.push(format!("{indent}{statement}"));
                }
            }
        }
        for child in &node.children {
            let label = child.label.clone().unwrap_or_default();
            if let Some(alias) = aliases.get(&child.key) {
                lines.push(format!(
                    "{indent}{}({alias}, {}) {{",
                    child.btype,
                    mermaid_string(&label)
                ));
                self.emit_elements_and_boundaries(lines, child, depth + 1, aliases);
                lines.push(format!("{indent}}}"));
            }
        }
    }

    fn element_statement(
        &self,
        element: &Element,
        aliases: &HashMap<String, String>,
    ) -> Option<String> {
        let alias = aliases.get(&element.key)?;
        match element.kind {
            ElementKind::Person => {
                let ty = if self.external(element) { "Person_Ext" } else { "Person" };
                Some(format!(
                    "{ty}({alias}, {}, {})",
                    mermaid_string(&element.name),
                    mermaid_string(&element.description)
                ))
            }
            ElementKind::SoftwareSystem => {
                let ty = self.system_type(element);
                Some(format!(
                    "{ty}({alias}, {}, {})",
                    mermaid_string(&element.name),
                    mermaid_string(&element.description)
                ))
            }
            ElementKind::Container => {
                let ty = self.container_type(element);
                Some(format!(
                    "{ty}({alias}, {}, {}, {})",
                    mermaid_string(&element.name),
                    mermaid_string(&element.technology),
                    mermaid_string(&element.description)
                ))
            }
            ElementKind::Component | ElementKind::Custom => Some(format!(
                "Component({alias}, {}, {}, {})",
                mermaid_string(&element.name),
                mermaid_string(&element.technology),
                mermaid_string(&element.description)
            )),
            _ => None,
        }
    }

    fn external(&self, element: &Element) -> bool {
        element.tags.iter().any(|t| t.eq_ignore_ascii_case("external"))
    }

    fn database(&self, element: &Element) -> bool {
        let tags = element
            .tags
            .iter()
            .any(|t| t.to_ascii_lowercase().contains("database") || t.eq_ignore_ascii_case("db"));
        if tags {
            return true;
        }
        let tech = element.technology.to_ascii_lowercase();
        ["database", "postgres", "mysql", "sqlite", "mongo"]
            .iter()
            .any(|k| tech.contains(k))
            || regex_word(&tech, "sql")
    }

    fn queue(&self, element: &Element) -> bool {
        element.tags.iter().any(|t| {
            let lower = t.to_ascii_lowercase();
            ["queue", "broker", "kafka", "rabbit"]
                .iter()
                .any(|k| lower.contains(k))
        })
    }

    fn system_type(&self, element: &Element) -> &'static str {
        let ext = self.external(element);
        if self.database(element) {
            if ext {
                "SystemDb_Ext"
            } else {
                "SystemDb"
            }
        } else if ext {
            "System_Ext"
        } else {
            "System"
        }
    }

    fn container_type(&self, element: &Element) -> &'static str {
        if self.queue(element) {
            "ContainerQueue"
        } else if self.database(element) {
            "ContainerDb"
        } else {
            "Container"
        }
    }
}

fn insert_boundary(node: &mut BoundaryNode, path: &[BoundaryNode], key: &str) {
    let Some(boundary) = path.first() else {
        node.elements.push(key.to_string());
        return;
    };
    let pos = match node.children.iter().position(|c| c.key == boundary.key) {
        Some(pos) => pos,
        None => {
            node.children.push(boundary.clone());
            node.children.len() - 1
        }
    };
    insert_boundary(&mut node.children[pos], &path[1..], key);
}

#[derive(Clone)]
struct BoundaryNode {
    key: String,
    label: Option<String>,
    btype: String,
    children: Vec<BoundaryNode>,
    elements: Vec<String>,
}

impl BoundaryNode {
    fn new() -> Self {
        Self {
            key: String::new(),
            label: None,
            btype: String::new(),
            children: Vec::new(),
            elements: Vec::new(),
        }
    }

    fn boundary(key: &str, label: &str, btype: &str) -> Self {
        Self {
            key: key.to_string(),
            label: Some(label.to_string()),
            btype: btype.to_string(),
            children: Vec::new(),
            elements: Vec::new(),
        }
    }
}

const PROPERTY_SETTERS: [&str; 10] = [
    "name",
    "description",
    "technology",
    "tag",
    "tags",
    "url",
    "instances",
    "healthcheck",
    "properties",
    "perspectives",
];

fn alias_base(key: &str) -> String {
    let mut raw: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if raw.is_empty() || raw.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        raw = format!("n_{raw}");
    }
    raw
}

fn clean_title(value: &str) -> String {
    value
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn mermaid_string(value: &str) -> String {
    let raw = value
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .replace('"', "'")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    format!("\"{raw}\"")
}

fn regex_word(text: &str, needle: &str) -> bool {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(pos) = text[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        let end = abs + needle.len();
        let after_ok = end >= bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const GETTING_STARTED: &str = r#"workspace {
    model {
        user = person "User"
        softwareSystem = softwareSystem "Software System"
        user -> softwareSystem "Uses"
    }
    views {
        systemContext softwareSystem {
            include *
            autolayout
        }
        theme default
    }
}"#;

    #[test]
    fn translates_getting_started() {
        assert_eq!(
            translate(GETTING_STARTED).unwrap(),
            "C4Context\ntitle Structurizr diagram\nPerson(user, \"User\", \"\")\nSystem(softwareSystem, \"Software System\", \"\")\nRel(user, softwareSystem, \"Uses\", \"\")\n"
        );
    }

    #[test]
    fn renders_getting_started_to_svg() {
        let svg = render(GETTING_STARTED).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("User"));
        assert!(svg.contains("Software System"));
    }

    #[test]
    fn container_view_wraps_groups_in_boundaries() {
        let source = r#"workspace {
  model {
    system = softwareSystem "System" {
      group "Services" {
        api = container "API" "The API" "Ruby"
        db = container "DB" "The DB" "PostgreSQL"
      }
      api -> db "Reads"
    }
  }
  views {
    container system {
      include *
    }
  }
}"#;
        let out = translate(source).unwrap();
        assert!(out.contains("C4Container"));
        assert!(out.contains("System_Boundary(system, \"System\") {"));
        assert!(out.contains("Boundary(services, \"Services\") {"));
        assert!(out.contains("Container(api, \"API\", \"Ruby\", \"The API\")"));
        let svg = render(source).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Services"));
    }

    #[test]
    fn hierarchical_component_view_resolves_paths() {
        let source = r#"workspace {
  !identifiers hierarchical
  model {
    employee = person "Employee"
    system = softwareSystem "System" {
      application = container "Application" {
        controller = component "Controller" "Handles requests" "Ruby"
        service = component "Service"
        controller -> service "Calls"
        employee -> controller "Uses"
      }
    }
  }
  views {
    component system.application {
      include *
    }
  }
}"#;
        let out = translate(source).unwrap();
        assert!(out.contains("C4Component"));
        assert!(out.contains("Boundary(system_application, \"Application\") {"));
        assert!(out.contains("Component(system_application_controller, \"Controller\", \"Ruby\", \"Handles requests\")"));
        assert!(out.contains("Rel(employee, system_application_controller, \"Uses\", \"\")"));
    }

    #[test]
    fn dynamic_view_keeps_relationship_order() {
        let source = r#"workspace {
  model {
    user = person "User"
    system = softwareSystem "System" {
      api = container "API"
      db = container "Database"
      api -> db "Queries"
    }
    user -> api "Signs in"
  }
  views {
    dynamic system {
      user -> api "Signs in"
      api -> db "Queries"
      autoLayout
    }
  }
}"#;
        let out = translate(source).unwrap();
        assert!(out.contains("C4Dynamic"));
        let first = out.find("Rel(user, api, \"Signs in\", \"\")").unwrap();
        let second = out.find("Rel(api, db, \"Queries\", \"\")").unwrap();
        assert!(first < second);
    }

    #[test]
    fn rejects_non_structurizr_sources() {
        assert!(render("flowchart TD\n  A --> B\n").is_err());
    }
}
