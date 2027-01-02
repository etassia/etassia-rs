//! Stage 4 dispatch. Owner: integration. Each type module is owned by its builder.
pub mod activity_puml;
pub mod architecture;
pub mod block;
pub mod c4;
pub mod class_diagram;
pub mod component;
pub mod ditaa;
pub mod d2;
pub mod dot;
pub mod structurizr;
pub mod er_diagram;
pub mod flowchart;
pub mod gantt;
pub mod gantt_puml;
pub mod git_log;
pub mod gitgraph;
pub mod info;
pub mod kanban;
pub mod mindmap;
pub mod mindmap_puml;
pub mod packet;
pub mod pie;
pub mod quadrant;
pub mod radar;
pub mod state_puml;
pub mod requirement;
pub mod sankey;
pub mod sequence;
pub mod sequence_puml;
pub mod state_diagram;
pub mod class_puml;
pub mod timeline;
pub mod timing_puml;
pub mod treemap;
pub mod user_journey;
pub mod xychart;
use crate::svg::{with_active_colors, with_active_font_family, with_active_theme, Theme};
use crate::Error;
use regex::Regex;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

fn regex_cell(cell: &'static OnceLock<Regex>, pattern: &'static str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("render directive regex"))
}

fn directive_block_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r"(?s)%%\{(.*?)\}%%")
}

fn directive_theme_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r#"(?i)["']?theme["']?\s*:\s*["']?([A-Za-z_-]+)"#)
}

fn frontmatter_block_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r"(?ms)\A\s*---[ \t]*\n(.*?)\n---[ \t]*(?:\n|\z)")
}

fn frontmatter_theme_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r#"(?m)^\s*theme\s*:\s*["']?([A-Za-z_-]+)"#)
}

fn directive_font_family_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r#"(?i)["']?fontFamily["']?\s*:\s*["']([^"']+)["']"#)
}

fn theme_variables_block_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r#"(?is)["']?themeVariables["']?\s*:\s*\{([^}]*)\}"#)
}

fn theme_variable_pair_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    regex_cell(&CELL, r#"(?is)["']([A-Za-z0-9_]+)["']\s*:\s*["']([^"']+)["']"#)
}

/// Interns dynamic theme-override strings once per distinct value so steady-state
/// renders neither copy them into the static theme tables nor leak per call.
fn intern_override(value: &str) -> &'static str {
    static POOL: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut pool = POOL
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if let Some(existing) = pool.get(value) {
        return existing;
    }
    let leaked: &'static str = Box::leak(value.to_string().into_boxed_str());
    pool.insert(leaked);
    leaked
}

/// Default deterministic source-size bound for native rendering (16 MiB).
pub const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// Render options accepted by [`render_with_options`]. Only options the Rust
/// renderers can reproduce byte-identically are accepted; anything else is
/// reported as `Unported` so the Ruby pipeline keeps the call.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct RenderOptions {
    pub notation: Option<String>,
    pub theme: Option<String>,
    pub layout_engine: Option<String>,
    pub today: Option<String>,
    pub verbose: bool,
    pub metadata: bool,
    pub max_source_bytes: Option<usize>,
}

impl RenderOptions {
    /// Parse the JSON options object used by the FFI and wasm bindings.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        if json.trim().is_empty() {
            return Ok(Self::default());
        }
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| {
            Error::Parse {
                class: "InvalidArgument".into(),
                message: e.to_string(),
                line: 0,
                col: 0,
            }
        })?;
        let object = value.as_object().ok_or_else(|| invalid("options must be a JSON object"))?;
        let mut options = Self::default();
        for (key, value) in object {
            match key.as_str() {
                "notation" => options.notation = optional_string(value, key)?,
                "theme" => options.theme = optional_string(value, key)?,
                "layout_engine" => options.layout_engine = optional_string(value, key)?,
                "today" => options.today = optional_string(value, key)?,
                "verbose" => {
                    options.verbose = match value {
                        serde_json::Value::Null => false,
                        serde_json::Value::Bool(flag) => *flag,
                        _ => return Err(invalid("verbose must be a boolean")),
                    };
                }
                "metadata" => {
                    options.metadata = match value {
                        serde_json::Value::Null => false,
                        serde_json::Value::Bool(flag) => *flag,
                        _ => return Err(invalid("metadata must be a boolean")),
                    };
                }
                "max_source_bytes" => {
                    options.max_source_bytes = match value {
                        serde_json::Value::Null => None,
                        serde_json::Value::Number(n) => Some(
                            n.as_u64()
                                .ok_or_else(|| invalid("max_source_bytes must be a non-negative integer"))?
                                as usize,
                        ),
                        _ => return Err(invalid("max_source_bytes must be a non-negative integer")),
                    };
                }
                other => return Err(Error::Unported(format!("option:{other}"))),
            }
        }
        Ok(options)
    }
}

fn invalid(message: &str) -> Error {
    Error::Parse {
        class: "InvalidArgument".into(),
        message: message.into(),
        line: 0,
        col: 0,
    }
}

fn optional_string(value: &serde_json::Value, key: &str) -> Result<Option<String>, Error> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(text) => Ok(Some(text.clone())),
        _ => Err(invalid(&format!("{key} must be a string"))),
    }
}

/// Render `source` to SVG, or Err(Unported) when the type has no Rust renderer.
///
/// Ruby's `Source.normalize` turns every `\r\n` and lone `\r` into `\n` before any
/// type sees the source, so the renderers below only ever read LF input.
pub fn render(source: &str) -> Result<String, Error> {
    render_with_options(source, &RenderOptions::default())
}

/// Render with engine options. Unsupported option values return `Unported`
/// so callers can fall back to the Ruby pipeline.
pub fn render_with_options(source: &str, options: &RenderOptions) -> Result<String, Error> {
    let limit = options.max_source_bytes.unwrap_or(MAX_SOURCE_BYTES);
    if source.len() > limit {
        return Err(Error::Parse {
            class: "LimitError".into(),
            message: format!("source exceeds max_source_bytes ({limit})"),
            line: 0,
            col: 0,
        });
    }
    validate_options(source, options)?;
    let theme = match options.theme.as_deref() {
        None => directive_theme(source),
        Some(name) => Some(
            Theme::get(name)
                .ok_or_else(|| Error::Unported(format!("theme:{name}")))?,
        ),
    };
    with_active_theme(theme, || {
        with_active_font_family(directive_font_family(source), || {
            with_active_colors(directive_theme_variables(source), || render_inner(source))
        })
    })
}

fn mapped_theme_name(name: &str) -> Option<Theme> {
    let mapped = match name.to_ascii_lowercase().as_str() {
        "default" | "base" | "neo" | "classic" | "neutral"
        | "redux" | "redux-color" | "auto" => Some("default"),
        "dark" | "neo-dark" | "classic-dark" | "redux-dark" => Some("dark"),
        "light" | "forest" | "redux-neutral" => Some("light"),
        "high_contrast" => Some("high_contrast"),
        _ => None,
    };
    mapped.and_then(Theme::get)
}

/// Reads a Mermaid init directive or frontmatter config theme setting; an
/// explicit render option overrides it. Unknown names are ignored.
fn directive_theme(source: &str) -> Option<Theme> {
    let mut selected = None;
    if source.contains("%%{") {
        for directive in directive_block_re().captures_iter(source) {
            if let Some(caps) = directive_theme_re().captures(&directive[1]) {
                if let Some(theme) = mapped_theme_name(&caps[1]) {
                    selected = Some(theme);
                }
            }
        }
    }
    selected.or_else(|| frontmatter_theme(source))
}

fn frontmatter_theme(source: &str) -> Option<Theme> {
    if !source.contains("---") {
        return None;
    }
    let block = frontmatter_block_re().captures(source)?;
    let name = frontmatter_theme_re().captures(&block[1])?;
    mapped_theme_name(&name[1])
}

/// Reads a Mermaid init directive's fontFamily (top-level or under config).
fn directive_font_family(source: &str) -> Option<&'static str> {
    if !source.contains("%%{") {
        return None;
    }
    let mut selected: Option<String> = None;
    for directive in directive_block_re().captures_iter(source) {
        if let Some(caps) = directive_font_family_re().captures(&directive[1]) {
            let value = caps[1].trim();
            if !value.is_empty() {
                selected = Some(value.to_string());
            }
        }
    }
    selected.as_deref().map(intern_override)
}

fn map_theme_variable(name: &str) -> Option<&'static str> {
    match name {
        "primaryColor" | "mainBkg" => Some("node_fill"),
        "primaryTextColor" | "textColor" => Some("label_text"),
        "lineColor" => Some("edge_stroke"),
        "primaryBorderColor" => Some("node_stroke"),
        "secondaryColor" => Some("surface"),
        "tertiaryColor" => Some("surface_variant"),
        "background" => Some("background"),
        "titleColor" | "titleTextColor" => Some("title_text"),
        "nodeBorder" => Some("node_stroke"),
        "edgeLabelBackground" => Some("background"),
        "noteBkgColor" => Some("note_fill"),
        "clusterBkg" => Some("group_background"),
        "clusterBorder" => Some("border"),
        _ => None,
    }
}

fn directive_theme_variables(source: &str) -> Vec<(String, &'static str)> {
    if !source.contains("%%{") || !source.contains("themeVariables") {
        return Vec::new();
    }
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for block in theme_variables_block_re().captures_iter(source) {
        for pair in theme_variable_pair_re().captures_iter(&block[1]) {
            let Some(key) = map_theme_variable(&pair[1]) else { continue };
            let value = pair[2].trim();
            if value.is_empty() {
                continue;
            }
            let interned = intern_override(value);
            if let Some(existing) = out.iter_mut().find(|(k, _)| k == key) {
                existing.1 = interned;
            } else {
                out.push((key.to_string(), interned));
            }
        }
    }
    out
}

fn validate_options(source: &str, options: &RenderOptions) -> Result<(), Error> {
    if let Some(engine) = options.layout_engine.as_deref() {
        if engine != "grid" {
            return Err(Error::Unported(format!("layout_engine:{engine}")));
        }
    }
    let needs_notation = options.notation.is_some();
    let needs_plantuml_theme = options.theme.as_deref().is_some_and(|name| name != "default");
    if !needs_notation && !needs_plantuml_theme {
        return Ok(());
    }
    let mermaid = crate::parse::detect_mermaid_body(source).is_some();
    let dot = crate::parse::detect_dot(source);
    let structurizr = crate::parse::detect_structurizr(source);
    let d2 = crate::parse::detect_d2(source);
    let plantuml = if needs_plantuml_theme || options.notation.as_deref() == Some("plantuml") {
        !mermaid && !dot && !structurizr && !d2 && crate::detect(source).is_some()
    } else {
        false
    };
    if let Some(notation) = options.notation.as_deref() {
        match notation {
            "mermaid" if mermaid => {}
            "plantuml" if plantuml => {}
            "dot" if dot => {}
            "structurizr" if structurizr => {}
            "d2" if d2 => {}
            other => return Err(Error::Unported(format!("notation:{other}"))),
        }
    }
    if plantuml && options.theme.as_deref().is_some_and(|name| name != "default") {
        return Err(Error::Unported("theme:plantuml".into()));
    }
    Ok(())
}

fn render_inner(source: &str) -> Result<String, Error> {
    let normalized;
    let source = if source.contains('\r') {
        normalized = source.replace("\r\n", "\n").replace('\r', "\n");
        normalized.as_str()
    } else {
        source
    };
    if source.contains("@start")
        && (source.contains("!python") || source.contains("!{"))
    {
        return Err(Error::Unported("plantuml:python-preprocessor".into()));
    }
    let ty = crate::detect(source).ok_or_else(|| Error::Unported("unknown".into()))?;
    let rendered = match ty.as_str() {
        "component" => component::render(source, component::Family::Component),
        "usecase" => component::render(source, component::Family::Usecase),
        "timing" => timing_puml::render(source),
        "ditaa" => ditaa::render(source),
        "dot" => dot::render(source),
        "structurizr" => structurizr::render(source),
        "d2" => d2::render(source),
        "git" => git_log::render(source),
        "info" => info::render(source),
        "pie" => pie::render(source),
        "packet" => packet::render(source),
        "sankey" => sankey::render(source),
        "timeline" => timeline::render(source),
        "treemap" => treemap::render(source),
        "quadrant" => quadrant::render(source),
        "radar" => radar::render(source),
        "xychart" => xychart::render(source),
        "user_journey" => user_journey::render(source),
        "kanban" => kanban::render(source),
        "mindmap" => {
            // The Mermaid mindmap and PlantUML's Tree mindmap share the
            // type name; the wrapper picks the PlantUML lane.
            if crate::parse::detect_mindmap(source) {
                mindmap_puml::render(source)
            } else {
                mindmap::render(source)
            }
        }
        // The gantt type names both mermaid's gantt DSL and the PlantUML
        // @startgantt wrapper; the wrapper picks the PlantUML lane.
        "activity" => activity_puml::render(source),
        "gantt" => {
            if crate::parse::is_puml_gantt(source) {
                gantt_puml::render(source)
            } else {
                gantt::render(source)
            }
        }
        "gitgraph" => gitgraph::render(source),
        "er_diagram" => er_diagram::render(source),
        "requirement" => requirement::render(source),
        "c4" => c4::render(source),
        "block" => block::render(source),
        "architecture" => architecture::render(source),
        // The sequence type names both mermaid's sequenceDiagram and the
        // PlantUML family; a source the family claims picks the PlantUML
        // lane.
        "sequence" => {
            if !crate::parse::detect_sequence_body(source)
                && crate::parse::detect_sequence(source)
            {
                sequence_puml::render(source)
            } else {
                sequence::render(source)
            }
        }
        // PlantUML's own state diagram (@startuml with state statements).
        "state" => state_puml::render(source),
        "state_diagram" => state_diagram::render(source),
        "class_diagram" => class_diagram::render(source),
        // The PlantUML class lane: any PlantUML opener no earlier family
        // claimed (Ruby reads the class reader as its fallback).
        "class" => class_puml::render(source),
        "flowchart" => {
            let body = crate::parse::body_cow(source);
            flowchart::render(&body)
        }
        other => Err(Error::Unported(other.to_string())),
    }?;
    let rendered = crate::accessibility::apply_owned(rendered, source);
    Ok(crate::plantuml_links::apply_owned(rendered, source))
}

#[cfg(test)]
mod option_tests {
    use super::*;

    #[test]
    fn parses_render_options_json() {
        let opts = RenderOptions::from_json(
            r#"{"notation":"plantuml","theme":"dark","layout_engine":"grid","today":"2026-01-02","verbose":true}"#,
        )
        .unwrap();
        assert_eq!(opts.notation.as_deref(), Some("plantuml"));
        assert_eq!(opts.theme.as_deref(), Some("dark"));
        assert_eq!(opts.layout_engine.as_deref(), Some("grid"));
        assert_eq!(opts.today.as_deref(), Some("2026-01-02"));
        assert!(opts.verbose);
        assert!(RenderOptions::from_json("").unwrap().theme.is_none());
        assert!(RenderOptions::from_json("[]").is_err());
        assert!(RenderOptions::from_json(r#"{"verbose":"yes"}"#).is_err());
    }

    #[test]
    fn theme_option_changes_rendered_colours() {
        let source = "flowchart TD\n  A --> B\n";
        let default = render(source).unwrap();
        let dark = render_with_options(
            source,
            &RenderOptions { theme: Some("dark".into()), ..RenderOptions::default() },
        )
        .unwrap();
        assert_ne!(default, dark);
        let node_fill = Theme::get("dark").unwrap().color("node_fill").unwrap();
        assert!(dark.contains(node_fill), "dark node fill {node_fill} missing");
    }

    #[test]
    fn unsupported_option_values_are_unported() {
        let source = "flowchart TD\n  A --> B\n";
        for options in [
            RenderOptions { layout_engine: Some("elk".into()), ..RenderOptions::default() },
            RenderOptions { theme: Some("missing".into()), ..RenderOptions::default() },
            RenderOptions { notation: Some("plantuml".into()), ..RenderOptions::default() },
        ] {
            assert!(matches!(render_with_options(source, &options), Err(Error::Unported(_))));
        }
    }

    #[test]
    fn notation_option_matches_the_source() {
        let mermaid = "flowchart TD\n  A --> B\n";
        assert!(render_with_options(
            mermaid,
            &RenderOptions { notation: Some("mermaid".into()), ..RenderOptions::default() },
        )
        .is_ok());
        let plantuml = "@startuml\nAlice -> Bob : hello\n@enduml\n";
        assert!(render_with_options(
            plantuml,
            &RenderOptions { notation: Some("plantuml".into()), ..RenderOptions::default() },
        )
        .is_ok());
    }

    #[test]
    fn init_directive_selects_a_builtin_theme() {
        let plain = "sequenceDiagram\n  Alice->>Bob: Hello\n";
        let dark = "%%{init:{'theme':'dark'}}%%\nsequenceDiagram\n  Alice->>Bob: Hello\n";
        let default_svg = render(plain).unwrap();
        let dark_svg = render(dark).unwrap();
        assert_ne!(default_svg, dark_svg);
        assert!(dark_svg.contains("#2d2d30"));
        let base = "%%{init:{'theme':'base'}}%%\nsequenceDiagram\n  Alice->>Bob: Hello\n";
        assert_eq!(render(base).unwrap(), default_svg);
    }

    #[test]
    fn init_directive_selects_a_font_family_for_flowchart() {
        let source = "%%{init: {\"fontFamily\": \"Courier\"}}%%\nflowchart TD\n  A --> B\n";
        let svg = render(source).unwrap();
        assert!(svg.contains("font-family=\"Courier\""));
        let plain = render("flowchart TD\n  A --> B\n").unwrap();
        assert!(!plain.contains("Courier"));
    }

    #[test]
    fn init_directive_maps_theme_variables() {
        let source = "%%{init: {\"themeVariables\": {\"primaryColor\": \"#ff0000\"}}}%%\nflowchart TD\n  A --> B\n";
        let svg = render(source).unwrap();
        assert!(svg.contains("fill=\"#ff0000\""));
    }
}
