//! Rewrites PlantUML `[[url]]` text elements into SVG anchors without
//! changing the layout positions the renderer produced.

use regex::Regex;
use std::sync::OnceLock;

pub fn apply_owned(svg: String, source: &str) -> String {
    if !source.contains("@start") || !source.contains("[[") {
        return svg;
    }
    let text_re = text_re();
    let link_re = link_re();
    text_re
        .replace_all(&svg, |caps: &regex::Captures| {
            let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let content = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            match link_re.captures(content) {
                Some(m) => {
                    let url = escape(m.get(1).map(|x| x.as_str()).unwrap_or(""));
                    let label_raw = m.get(2).map(|x| x.as_str()).unwrap_or("").trim();
                    let label = if label_raw.is_empty() {
                        m.get(1).map(|x| x.as_str()).unwrap_or("")
                    } else {
                        label_raw
                    };
                    format!(
                        "<a href=\"{url}\"><text{attrs}>{}</text></a>",
                        escape(label)
                    )
                }
                None => whole.to_string(),
            }
        })
        .into_owned()
}

fn text_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"(?s)<text([^>]*)>([^<]*)</text>").expect("text pattern"))
}

fn link_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r"(?s)\A\[\[\[?([^\s\[\]]+)(?:\s+([^\[\]]+?))?\]?\]\]\z")
            .expect("link pattern")
    })
}

/// Borrowing form kept for callers that already hold an SVG string.
pub fn apply(svg: &str, source: &str) -> String {
    apply_owned(svg.to_string(), source)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_note_links_only_for_plantuml_sources() {
        let svg = "<text fill=\"#000\">[[https://example.com]]</text>";
        assert_eq!(
            apply(svg, "@startuml\nnote: [[https://example.com]]\n@enduml"),
            "<a href=\"https://example.com\"><text fill=\"#000\">https://example.com</text></a>"
        );
        assert_eq!(apply(svg, "flowchart TD\nA"), svg);
    }
}
