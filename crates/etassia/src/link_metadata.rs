//! Mermaid link actions (`click` / `link`) → href, tooltip and target.

/// A parsed external link action.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinkAction {
    pub(crate) href: String,
    pub(crate) tooltip: Option<String>,
    pub(crate) target: Option<String>,
}

fn tokens(text: &str) -> Vec<(bool, String)> {
    let mut out = vec![];
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] == '"' {
            let start = i + 1;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            out.push((true, chars[start..i].iter().collect()));
            if i < chars.len() {
                i += 1;
            }
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            out.push((false, chars[start..i].iter().collect()));
        }
    }
    out
}

fn presence(value: String) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Parse a Mermaid link action, either a raw `click` action
/// (`href "url" "tooltip" _blank`, `"url" "tooltip" _self`) or the tail of a
/// class `link` statement (`"url" "tooltip"`). Returns None for callbacks.
pub(crate) fn parse_action(text: &str) -> Option<LinkAction> {
    let mut tokens = tokens(text.trim());
    if tokens.is_empty() {
        return None;
    }
    if !tokens[0].0 && tokens[0].1 == "href" {
        tokens.remove(0);
    } else if !tokens[0].0 && tokens[0].1 == "call" {
        return None;
    } else if !tokens[0].0 {
        return None;
    }
    if tokens.is_empty() || !tokens[0].0 {
        return None;
    }
    let href = tokens.remove(0).1;
    let mut tooltip = None;
    let mut target = None;
    if !tokens.is_empty() && tokens[0].0 {
        tooltip = presence(tokens.remove(0).1);
    }
    if !tokens.is_empty() && !tokens[0].0 {
        target = presence(tokens[0].1.clone());
    }
    let href = normalize_href(&href);
    if href.is_empty() {
        return None;
    }
    Some(LinkAction {
        href,
        tooltip,
        target,
    })
}

/// Mermaid serialises URLs as a browser URL object, which adds the root
/// slash to an origin with no path (`http://example.com` -> `.../`).
pub(crate) fn normalize_href(href: &str) -> String {
    for scheme in ["https://", "http://"] {
        if let Some(rest) = href.strip_prefix(scheme) {
            let boundary = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            if boundary == 0 {
                return href.to_string();
            }
            let next = rest[boundary..].chars().next();
            if next.is_none() || matches!(next, Some('?' | '#')) {
                return format!("{scheme}{}/{}", &rest[..boundary], &rest[boundary..]);
            }
            return href.to_string();
        }
    }
    href.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_link_action() {
        let a = parse_action("\"https://example.com/a\" \"Tip\" _blank").unwrap();
        assert_eq!(a.href, "https://example.com/a");
        assert_eq!(a.tooltip.as_deref(), Some("Tip"));
        assert_eq!(a.target.as_deref(), Some("_blank"));
    }

    #[test]
    fn parses_href_keyword_and_normalises_origin() {
        let a = parse_action("href \"https://example.com\" \"Tip\"").unwrap();
        assert_eq!(a.href, "https://example.com/");
        assert_eq!(a.tooltip.as_deref(), Some("Tip"));
        assert_eq!(a.target, None);
    }

    #[test]
    fn ignores_callbacks() {
        assert!(parse_action("call fn()").is_none());
        assert!(parse_action("cb \"tip\"").is_none());
    }
}
