//! Accessibility metadata (`accTitle`, `accDescr`) ported from Ruby
//! `Etassia::Accessibility`: the SVG document exposes the same accessible
//! name and description Mermaid.js writes into `<title>` and `<desc>`.

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_ruby_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
}

fn ruby_strip(s: &str) -> &str {
    s.trim_matches(|c| is_ruby_space(c) || c == '\0')
}

fn normalize_title(raw: &str) -> String {
    ruby_strip(raw).to_string()
}

fn normalize_description(raw: &str) -> String {
    let trimmed = ruby_strip(raw);
    let mut out = String::with_capacity(trimmed.len());
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            out.push('\n');
            while matches!(chars.peek(), Some(&next) if is_ruby_space(next)) {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Matches `\bacc(?:Title|Descr)\b` case-insensitively at `at`.
fn keyword_at(chars: &[char], at: usize) -> Option<(usize, bool)> {
    if at > 0 && is_word(chars[at - 1]) {
        return None;
    }
    for (literal, is_title) in [("acctitle", true), ("accdescr", false)] {
        let end = at + literal.len();
        if end <= chars.len()
            && (end == chars.len() || !is_word(chars[end]))
            && chars[at..end]
                .iter()
                .zip(literal.chars())
                .all(|(a, b)| a.to_ascii_lowercase() == b)
        {
            return Some((end, is_title));
        }
    }
    None
}

/// Reads the statement at keyword `start..finish` and returns the new scan
/// position (mirroring the Ruby scanner's `read_statement`/`read_value`).
fn read_statement(
    chars: &[char],
    start: usize,
    finish: usize,
    is_title: bool,
    title: &mut Option<String>,
    description: &mut Option<String>,
) -> usize {
    let len = chars.len();
    let line_start = chars[..start]
        .iter()
        .rposition(|&c| c == '\n')
        .map(|p| p + 1)
        .unwrap_or(0);
    let prefix: String = chars[line_start..start].iter().collect();
    if prefix.contains("%%") || prefix.chars().filter(|&c| c == '"').count() % 2 == 1 {
        return finish;
    }
    let mut position = finish;
    while position < len && matches!(chars[position], ' ' | '\t') {
        position += 1;
    }
    let symbol = match chars.get(position) {
        Some(':') => ':',
        Some('{') => '{',
        _ => return finish,
    };
    position += 1;
    while position < len && matches!(chars[position], ' ' | '\t') {
        position += 1;
    }
    if symbol == '{' && is_title {
        return finish;
    }
    if symbol == '{' {
        let close = (position..len).find(|&i| chars[i] == '}');
        let raw: String = match close {
            Some(end) => chars[position..end].iter().collect(),
            None => chars[position..].iter().collect(),
        };
        *description = Some(normalize_description(&raw));
        return close.map_or(len, |end| end + 1);
    }
    let newline = (position..len).find(|&i| chars[i] == '\n');
    let end = newline.unwrap_or(len);
    let raw: String = chars[position..end].iter().collect();
    if is_title {
        *title = Some(normalize_title(&raw));
    } else {
        *description = Some(normalize_description(&raw));
    }
    newline.unwrap_or(len)
}

fn contains_acc(source: &str) -> bool {
    source
        .as_bytes()
        .windows(3)
        .any(|window| window.eq_ignore_ascii_case(b"acc"))
}

/// Extracts `(title, description)` from the Mermaid body of `source`.
pub fn extract(source: &str) -> (Option<String>, Option<String>) {
    if !contains_acc(source) {
        return (None, None);
    }
    let body = crate::parse::body_cow(source);
    let chars: Vec<char> = body.chars().collect();
    let mut title = None;
    let mut description = None;
    let mut position = 0;
    while position < chars.len() {
        if let Some((finish, is_title)) = keyword_at(&chars, position) {
            position = read_statement(
                &chars,
                position,
                finish,
                is_title,
                &mut title,
                &mut description,
            );
        } else {
            position += 1;
        }
    }
    (
        title.filter(|s| !s.is_empty()),
        description.filter(|s| !s.is_empty()),
    )
}

/// Injects the accessibility attributes and `<title>`/`<desc>` children into
/// `svg`, matching Ruby `Svg::Document#to_xml` byte for byte.
pub fn apply_owned(svg: String, source: &str) -> String {
    let (title, description) = extract(source);
    if title.is_none() && description.is_none() {
        return svg;
    }
    let Some(close) = svg.find("\n>\n") else {
        return svg;
    };
    let mut out = String::with_capacity(svg.len() + 96);
    out.push_str(&svg[..close]);
    if title.is_some() {
        out.push_str("\n aria-labelledby=\"chart-title\"");
    }
    if description.is_some() {
        out.push_str("\n aria-describedby=\"chart-desc\"");
    }
    out.push_str("\n>\n");
    if let Some(text) = &title {
        out.push_str(&format!(
            "<title id=\"chart-title\">{}</title>\n",
            crate::svg::escape_text(text)
        ));
    }
    if let Some(text) = &description {
        out.push_str(&format!(
            "<desc id=\"chart-desc\">{}</desc>\n",
            crate::svg::escape_text(text)
        ));
    }
    out.push_str(&svg[close + 3..]);
    out
}

/// Borrowing form kept for callers that already hold an SVG string.
pub fn apply(svg: &str, source: &str) -> String {
    apply_owned(svg.to_string(), source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_single_line_statements() {
        let source = "graph LR\n  accTitle: Big decisions\n  accDescr: Flow chart\n  A --> B\n";
        assert_eq!(
            extract(source),
            (Some("Big decisions".into()), Some("Flow chart".into()))
        );
    }

    #[test]
    fn strips_block_indentation_and_ignores_comments() {
        let source =
            "gantt\n  accTitle: Gantt\n  accDescr {\n    One\n  Two\n  }\n  %% accTitle: No\n";
        assert_eq!(
            extract(source),
            (Some("Gantt".into()), Some("One\nTwo".into()))
        );
    }

    #[test]
    fn last_statement_wins_and_empty_clears() {
        let source =
            "graph LR\n  accTitle: First\n  accTitle: Second\n  accDescr: Kept\n  accDescr:\n";
        assert_eq!(extract(source), (Some("Second".into()), None));
    }

    #[test]
    fn ignores_frontmatter_and_quoted_keywords() {
        let source = "---\nconfig:\n  accTitle: Front\n---\ngraph LR\n  A[\"accTitle: Q\"] --> B\n  accTitle: Body\n";
        assert_eq!(extract(source), (Some("Body".into()), None));
    }

    #[test]
    fn injects_attributes_and_children_in_ruby_order() {
        let svg = "<svg\n width=\"10.0\"\n overflow=\"hidden\"\n role=\"img\"\n>\n<rect/>\n</svg>";
        let out = apply(
            svg,
            "graph LR\n  accTitle: A & B\n  accDescr: 1 < 2\n  A --> B\n",
        );
        assert_eq!(
            out,
            "<svg\n width=\"10.0\"\n overflow=\"hidden\"\n role=\"img\"\n aria-labelledby=\"chart-title\"\n aria-describedby=\"chart-desc\"\n>\n<title id=\"chart-title\">A &amp; B</title>\n<desc id=\"chart-desc\">1 &lt; 2</desc>\n<rect/>\n</svg>"
        );
    }
}
