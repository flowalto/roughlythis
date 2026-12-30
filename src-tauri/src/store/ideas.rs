use super::{Decision, Store, json_col, log_decision, new_id, rows};
use crate::error::{Error, Result};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    pub original: String,
    pub origin: String,
    pub liked: bool,
    pub title: String,
    pub take: String,
    pub reasons: Value,
    pub against: String,
    pub size: String,
    /// The PM's order of worth, from 1. The founder's own order is `position`.
    pub rank: Option<i64>,
    /// False once the founder, or the PM withdrawing its own idea, set it aside.
    pub open: bool,
    pub judged_at: Option<String>,
    pub item_id: Option<String>,
    pub milestone: Option<i64>,
    pub pinned: bool,
    pub built: bool,
}

impl Idea {
    /// In the founder's table: theirs, or one of the PM's they backed.
    pub fn is_founders(&self) -> bool {
        self.origin == "founder" || self.liked
    }
}

pub(super) fn load(db: &Connection, clause: &str, args: impl rusqlite::Params) -> Result<Vec<Idea>> {
    // An idea can have several items from before one idea meant one item. The first
    // unfinished one speaks for it, and it is built only when all of them are.
    let sql = format!(
        "SELECT i.*, m.id AS item_id, m.milestone, COALESCE(m.pinned,0) AS pinned, m.built_at IS NOT NULL AS built
         FROM ideas i LEFT JOIN roadmap_items m ON m.id=(
           SELECT id FROM roadmap_items WHERE idea_id=i.id ORDER BY built_at IS NOT NULL, created_at, id LIMIT 1) {clause}"
    );
    rows(db, &sql, args, |r| {
        Ok(Idea {
            id: r.get("id")?,
            original: r.get("original")?,
            origin: r.get("origin")?,
            liked: r.get("liked")?,
            title: r.get("title")?,
            take: r.get("take")?,
            reasons: json_col(r, "reasons")?,
            against: r.get("against")?,
            size: r.get("size")?,
            rank: r.get("rank")?,
            open: r.get::<_, String>("status")? == "inbox",
            judged_at: r.get("investigated_at")?,
            item_id: r.get("item_id")?,
            milestone: r.get("milestone")?,
            pinned: r.get("pinned")?,
            built: r.get("built")?,
        })
    })
}

fn short_title(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or(text).trim();
    if line.chars().count() <= 72 { line.into() } else { line.chars().take(71).chain(['…']).collect() }
}

impl Store {
    pub fn ideas(&self, product_id: &str) -> Result<Vec<Idea>> {
        load(&self.product_db(product_id)?, "ORDER BY i.position", [])
    }

    pub fn idea(&self, product_id: &str, id: &str) -> Result<Idea> {
        load(&self.product_db(product_id)?, "WHERE i.id=?1", [id])?
            .pop()
            .ok_or_else(|| Error::user("That idea no longer exists."))
    }

    /// Saves the founder's words before anything tries to interpret them.
    pub fn add_idea(&self, product_id: &str, original: &str) -> Result<String> {
        if original.trim().is_empty() {
            return Err(Error::user("Type an idea first."));
        }
        let id = new_id("ide");
        self.product_db(product_id)?.execute(
            "INSERT INTO ideas (id,original,origin,title,status,position,created_at)
             VALUES (?1,?2,'founder',?3,'inbox',(SELECT COALESCE(MIN(position),0)-1 FROM ideas),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, original, short_title(original)],
        )?;
        Ok(id)
    }

    /// How much the founder cares, as an order: puts `id` where `before` is, or last.
    pub fn move_idea(&self, product_id: &str, id: &str, before: Option<&str>) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let mut order: Vec<String> = rows(&tx, "SELECT id FROM ideas WHERE id<>?1 ORDER BY position", [id], |r| r.get(0))?;
        let at = before.and_then(|b| order.iter().position(|i| i == b)).unwrap_or(order.len());
        order.insert(at, id.into());
        for (position, idea) in order.iter().enumerate() {
            tx.execute("UPDATE ideas SET position=?2 WHERE id=?1", params![idea, position as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The founder backs one of the PM's ideas, or takes that back.
    pub fn like_idea(&self, product_id: &str, id: &str, liked: bool) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        if tx.execute("UPDATE ideas SET liked=?2 WHERE id=?1 AND origin='pm' AND liked<>?2", params![id, liked])? > 0 {
            let action = if liked { "backed the PM's idea" } else { "no longer backs it" };
            log_decision(&tx, Decision { target: id, authority: "founder", action, ..Default::default() })?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets an idea aside, or brings it back. Its plan is hidden with it, not lost.
    pub fn set_idea_open(&self, product_id: &str, id: &str, open: bool) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        tx.execute("UPDATE ideas SET status=?2 WHERE id=?1", [id, if open { "inbox" } else { "rejected" }])?;
        let action = if open { "brought back" } else { "rejected" };
        log_decision(&tx, Decision { target: id, authority: "founder", action, ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }
}
