//! Built-in themes (generated from the Ruby YAML; see `gen_theme.rb`).

use super::theme_data;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// Static theme tables. Keys are `"section.name"`, e.g. `"colors.background"`.
#[derive(Debug)]
pub struct ThemeData {
    pub(super) name: &'static str,
    pub(super) description: &'static str,
    pub(super) strings: &'static [(&'static str, &'static str)],
    pub(super) numbers: &'static [(&'static str, f64)],
    pub(super) bools: &'static [(&'static str, bool)],
    pub(super) palettes: &'static [(&'static str, &'static [&'static str])],
}

/// A built-in theme: `Theme::get("default")`, `.color("background")`,
/// `.palette("flow_palette", i)`.
#[derive(Debug, Clone, Copy)]
pub struct Theme(&'static ThemeData);

thread_local! {
    static ACTIVE_THEME: Cell<Option<Theme>> = const { Cell::new(None) };
    static ACTIVE_FONT_FAMILY: Cell<Option<&'static str>> = const { Cell::new(None) };
    static ACTIVE_COLORS: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new());
}

/// Runs `f` with the current thread's selected built-in theme; restores the
/// previous selection afterwards so concurrent renders stay isolated.
pub fn with_active_theme<R>(theme: Option<Theme>, f: impl FnOnce() -> R) -> R {
    let previous = ACTIVE_THEME.with(|cell| cell.replace(theme));
    let result = f();
    ACTIVE_THEME.with(|cell| cell.set(previous));
    result
}

/// Runs `f` with per-render color overrides for the active theme.
pub fn with_active_colors<R>(
    overrides: Vec<(String, &'static str)>,
    f: impl FnOnce() -> R,
) -> R {
    let map: HashMap<String, &'static str> = overrides.into_iter().collect();
    let previous = ACTIVE_COLORS.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), map));
    let result = f();
    ACTIVE_COLORS.with(|cell| *cell.borrow_mut() = previous);
    result
}

/// Runs `f` with a per-render font-family override for the active theme.
pub fn with_active_font_family<R>(family: Option<&'static str>, f: impl FnOnce() -> R) -> R {
    let previous = ACTIVE_FONT_FAMILY.with(|cell| cell.replace(family));
    let result = f();
    ACTIVE_FONT_FAMILY.with(|cell| cell.set(previous));
    result
}

/// Matches a table key `"section.key"` without allocating the concatenation.
fn table_key_matches(full: &str, section: &str, key: &str) -> bool {
    let (full, section, key) = (full.as_bytes(), section.as_bytes(), key.as_bytes());
    full.len() == section.len() + 1 + key.len()
        && full.starts_with(section)
        && full[section.len()] == b'.'
        && &full[section.len() + 1..] == key
}

impl Theme {
    /// Looks up a built-in theme (`default`, `light`, `dark`, `high_contrast`).
    pub fn get(name: &str) -> Option<Theme> {
        theme_data::ALL.iter().find(|t| t.name == name).map(|t| Theme(t))
    }

    /// The `default` theme, or the theme selected for the current
    /// `render_with_options` call on this thread.
    pub fn default_theme() -> Theme {
        ACTIVE_THEME.with(|cell| {
            cell.get()
                .or_else(|| Theme::get("default"))
                .expect("builtin default theme")
        })
    }

    /// Theme name.
    pub fn name(&self) -> &'static str {
        self.0.name
    }

    /// Theme description.
    pub fn description(&self) -> &'static str {
        self.0.description
    }

    /// A colour from `colors.*` (e.g. `"node_fill"`), honoring per-render
    /// themeVariables overrides.
    pub fn color(&self, key: &str) -> Option<&'static str> {
        if let Some(value) = ACTIVE_COLORS.with(|cell| cell.borrow().get(key).copied()) {
            return Some(value);
        }
        self.string("colors", key)
    }

    /// A string value from any section (`typography.font_family`, `shapes.dash_pattern_dashed`, ...).
    pub fn string(&self, section: &str, key: &str) -> Option<&'static str> {
        if section == "typography" && key == "font_family" {
            if let Some(family) = ACTIVE_FONT_FAMILY.with(|cell| cell.get()) {
                return Some(family);
            }
        }
        self.0
            .strings
            .iter()
            .find(|(k, _)| table_key_matches(k, section, key))
            .map(|(_, v)| *v)
    }

    /// A numeric value (`typography.font_size_normal`, `spacing.node_margin`, ...).
    pub fn number(&self, section: &str, key: &str) -> Option<f64> {
        self.0
            .numbers
            .iter()
            .find(|(k, _)| table_key_matches(k, section, key))
            .map(|(_, v)| *v)
    }

    /// A boolean value (`effects.shadow_enabled`, ...).
    pub fn flag(&self, section: &str, key: &str) -> Option<bool> {
        self.0
            .bools
            .iter()
            .find(|(k, _)| table_key_matches(k, section, key))
            .map(|(_, v)| *v)
    }

    /// Colour `index % len` from a categorical palette (`"flow_palette"`, `"pie_palette"`, ...).
    pub fn palette(&self, name: &str, index: usize) -> Option<&'static str> {
        let p = self.0.palettes.iter().find(|(k, _)| *k == name)?.1;
        if p.is_empty() { None } else { Some(p[index % p.len()]) }
    }
}
