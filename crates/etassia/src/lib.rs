//! etassia: Rust runtime for Etassia. Unported types return
//! `Error::Unported` so callers can route to the Ruby fallback.
pub mod accessibility;
pub mod elk;
pub mod link_metadata;
pub mod error;
pub mod parse;
pub mod plantuml_links;
pub mod js_math;
pub mod render;
pub mod svg;
pub mod text;

/// The Rust runtime (renderer) version from the workspace manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use error::Error;
pub use parse::detect;
pub use render::{render, render_with_options, RenderOptions};
