//! The fixed wireframe vocabulary. The model fills in this shape and a React
//! renderer draws it; nothing model-written is ever executed.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frame {
    pub key: String,
    pub name: String,
    /// `existing` shows today's product, `proposed` a change to it.
    pub kind: FrameKind,
    pub goal: String,
    pub elements: Vec<Element>,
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
    Group { title: String, children: Vec<Element> },
    Dialog { title: String, children: Vec<Element> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    pub label: String,
    pub target: Option<String>,
}

pub fn validate(frames: &[Frame]) -> Result<()> {
    let keys: BTreeSet<&str> = frames.iter().map(|f| f.key.as_str()).collect();
    if keys.len() != frames.len() {
        return Err(Error::user("Two frames in the flow share a name."));
    }
    for frame in frames {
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
    let text = json!({"type": "string"});
    let target = json!({"type": ["string", "null"], "description": "key of the frame this leads to, or null"});
    let object = |kind: &str, mut properties: Value| {
        properties["kind"] = json!({"const": kind});
        let required: Vec<String> = properties.as_object().unwrap().keys().cloned().collect();
        json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
    };
    let leaves = vec![
        object("heading", json!({"text": text})),
        object("text", json!({"text": text})),
        object("notice", json!({"tone": {"enum": ["info", "success", "error"]}, "text": text})),
        object("field", json!({"label": text, "value": text, "required": {"type": "boolean"}, "error": {"type": ["string", "null"]}})),
        object("table", json!({"columns": {"type": "array", "items": text}, "rows": {"type": "array", "items": {"type": "array", "items": text}}})),
        object("button", json!({"label": text, "primary": {"type": "boolean"}, "target": target})),
        object("menu", json!({"label": text, "items": {"type": "array", "items": {
            "type": "object",
            "properties": {"label": text, "target": target},
            "required": ["label", "target"],
            "additionalProperties": false
        }}})),
    ];
    let children = json!({"type": "array", "items": {"anyOf": leaves}});
    let mut all = leaves.clone();
    all.push(object("group", json!({"title": text, "children": children})));
    all.push(object("dialog", json!({"title": text, "children": children})));
    json!({
        "type": "object",
        "properties": {
            "key": {"type": "string", "description": "short kebab-case name, unique in the flow"},
            "name": text,
            "kind": {"enum": ["existing", "proposed"]},
            "goal": text,
            "elements": {"type": "array", "items": {"anyOf": all}},
            "assumptions": {"type": "array", "items": text}
        },
        "required": ["key", "name", "kind", "goal", "elements", "assumptions"],
        "additionalProperties": false
    })
}
