//! The fixed wireframe vocabulary. The model fills in this shape and a React
//! renderer draws it; nothing model-written is ever executed.
//!
//! A frame is always a whole page: its menu, and everything on it in outline.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const MAX_FRAMES: usize = 7;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frame {
    pub key: String,
    pub name: String,
    /// `existing` shows today's product, `proposed` a change to it.
    pub kind: FrameKind,
    /// What happens here, as the caption under the frame.
    pub goal: String,
    /// The product's main menu, empty for a page without one.
    #[serde(default)]
    pub menu: Vec<String>,
    #[serde(default)]
    pub active: Option<String>,
    pub elements: Vec<Element>,
    /// Only on frames drawn before captions and pins.
    #[serde(default)]
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum FrameKind {
    Existing,
    Proposed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Element {
    Heading { text: String },
    Text { text: String },
    Notice { tone: String, text: String },
    Field { label: String, value: String, required: bool, error: Option<String> },
    Table { columns: Vec<String>, rows: Vec<Vec<String>> },
    Button { label: String, primary: bool, target: Option<String> },
    Menu { label: String, items: Vec<MenuItem> },
    /// One line of a list, with something short at its right-hand end.
    Row { label: String, value: String },
    /// Grey bars standing in for text whose wording does not matter.
    Lines { count: u8 },
    /// A grey box standing in for an image, chart or preview.
    Picture { label: String },
    /// Puts a number on the element after it and explains it under the frame.
    Pin { text: String },
    Columns { columns: Vec<Column> },
    Group { title: String, children: Vec<Element> },
    Dialog { title: String, children: Vec<Element> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub title: String,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    pub label: String,
    pub target: Option<String>,
}

pub fn validate(frames: &[Frame]) -> Result<()> {
    if frames.len() > MAX_FRAMES {
        return Err(Error::user(format!("The flow has {} frames. {MAX_FRAMES} is the most.", frames.len())));
    }
    let keys: BTreeSet<&str> = frames.iter().map(|f| f.key.as_str()).collect();
    if keys.len() != frames.len() {
        return Err(Error::user("Two frames in the flow share a name."));
    }
    for frame in frames {
        if frame.active.as_ref().is_some_and(|a| !frame.menu.contains(a)) {
            return Err(Error::user(format!("“{}” has an active menu entry that is not in its menu.", frame.name)));
        }
        check(&frame.elements, &frame.name, &keys, 0)?;
    }
    Ok(())
}

fn check(elements: &[Element], frame: &str, keys: &BTreeSet<&str>, depth: usize) -> Result<()> {
    if depth > 1 {
        return Err(Error::user(format!("“{frame}” nests its controls too deeply.")));
    }
    let known = |target: &Option<String>| match target {
        Some(t) if !keys.contains(t.as_str()) => {
            Err(Error::user(format!("“{frame}” has a control leading to a missing frame: {t}.")))
        }
        _ => Ok(()),
    };
    for element in elements {
        match element {
            Element::Button { target, .. } => known(target)?,
            Element::Menu { items, .. } => items.iter().try_for_each(|i| known(&i.target))?,
            Element::Group { children, .. } | Element::Dialog { children, .. } => check(children, frame, keys, depth + 1)?,
            Element::Columns { columns } => columns.iter().try_for_each(|c| check(&c.children, frame, keys, depth + 1))?,
            Element::Table { columns, rows } if rows.iter().any(|r| r.len() != columns.len()) => {
                return Err(Error::user(format!("“{frame}” has a table row that does not match its columns.")));
            }
            _ => {}
        }
    }
    Ok(())
}

/// JSON Schema for one frame, inlined so it needs no recursive references.
pub fn schema() -> Value {
    let text = |max: usize| json!({"type": "string", "maxLength": max});
    let target = json!({"type": ["string", "null"], "description": "key of the frame this leads to, or null"});
    let object = |kind: &str, mut properties: Value| {
        properties["kind"] = json!({"const": kind});
        let required: Vec<String> = properties.as_object().unwrap().keys().cloned().collect();
        json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
    };
    let leaves = vec![
        object("heading", json!({"text": text(60)})),
        object("text", json!({"text": text(90)})),
        object("notice", json!({"tone": {"enum": ["info", "success", "error"]}, "text": text(90)})),
        object("field", json!({"label": text(40), "value": text(60), "required": {"type": "boolean"}, "error": {"type": ["string", "null"], "maxLength": 90}})),
        object("table", json!({
            "columns": {"type": "array", "items": text(24), "maxItems": 6},
            "rows": {"type": "array", "items": {"type": "array", "items": text(40)}, "maxItems": 6}
        })),
        object("button", json!({"label": text(30), "primary": {"type": "boolean"}, "target": target})),
        object("menu", json!({"label": text(24), "items": {"type": "array", "maxItems": 8, "items": {
            "type": "object",
            "properties": {"label": text(24), "target": target},
            "required": ["label", "target"],
            "additionalProperties": false
        }}})),
        object("row", json!({"label": text(48), "value": text(28)})),
        object("lines", json!({"count": {"type": "integer", "minimum": 1, "maximum": 6}})),
        object("picture", json!({"label": text(40)})),
        object("pin", json!({"text": text(60)})),
    ];
    let children = json!({"type": "array", "items": {"anyOf": leaves}, "maxItems": 8});
    let mut all = leaves.clone();
    all.push(object("group", json!({"title": text(40), "children": children})));
    all.push(object("dialog", json!({"title": text(40), "children": children})));
    all.push(object("columns", json!({"columns": {"type": "array", "minItems": 2, "maxItems": 4, "items": {
        "type": "object",
        "properties": {"title": text(28), "children": children},
        "required": ["title", "children"],
        "additionalProperties": false
    }}})));
    json!({
        "type": "object",
        "properties": {
            "key": {"type": "string", "description": "short kebab-case name, unique in the flow"},
            "name": text(28),
            "kind": {"enum": ["existing", "proposed"]},
            "goal": {"type": "string", "maxLength": 90, "description": "one sentence on what happens here"},
            "menu": {"type": "array", "items": text(24), "maxItems": 10},
            "active": {"type": ["string", "null"], "description": "the menu entry this page is under, or null"},
            "elements": {"type": "array", "items": {"anyOf": all}, "maxItems": 14}
        },
        "required": ["key", "name", "kind", "goal", "menu", "active", "elements"],
        "additionalProperties": false
    })
}
