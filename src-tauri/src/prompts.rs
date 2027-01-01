//! Markdown instructions shipped with the app, with user overrides kept in the
//! data directory so an upgrade cannot replace them.

use crate::error::{Error, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

const DEFAULTS: &[(&str, &str)] = &[
    ("personality", include_str!("../../prompts/personality.md")),
    ("ux", include_str!("../../prompts/ux.md")),
    ("strategy", include_str!("../../prompts/strategy.md")),
    ("product-scan", include_str!("../../prompts/product-scan.md")),
    ("ideas", include_str!("../../prompts/ideas.md")),
    ("done", include_str!("../../prompts/done.md")),
    ("roadmap", include_str!("../../prompts/roadmap.md")),
    ("handoff", include_str!("../../prompts/handoff.md")),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub name: String,
    pub text: String,
    pub overridden: bool,
}

fn default(name: &str) -> Result<&'static str> {
    DEFAULTS.iter().find(|(n, _)| *n == name).map(|(_, text)| *text).ok_or_else(|| Error::user("Unknown prompt."))
}

fn path(root: &Path, name: &str) -> PathBuf {
    root.join("prompts").join(format!("{name}.md"))
}

/// Read on every call, so an edit on disk applies to the next request.
pub fn get(root: &Path, name: &str) -> Result<Prompt> {
    let shipped = default(name)?;
    let custom = std::fs::read_to_string(path(root, name)).ok().filter(|t| !t.trim().is_empty());
    Ok(Prompt { name: name.into(), overridden: custom.is_some(), text: custom.unwrap_or_else(|| shipped.into()) })
}

pub fn all(root: &Path) -> Result<Vec<Prompt>> {
    DEFAULTS.iter().map(|(name, _)| get(root, name)).collect()
}

/// `None` restores the shipped default.
pub fn set(root: &Path, name: &str, text: Option<&str>) -> Result<()> {
    default(name)?;
    let path = path(root, name);
    match text {
        Some(text) if !text.trim().is_empty() => {
            std::fs::create_dir_all(root.join("prompts"))?;
            std::fs::write(path, text)?;
        }
        _ if path.exists() => std::fs::remove_file(path)?,
        _ => {}
    }
    Ok(())
}
