use super::{Decision, Store, json_col, log_decision, new_id, roadmap, rows};
use crate::error::{Error, Result};
use rusqlite::{Connection, TransactionBehavior, params};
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
    /// When it was written, or the founder last said something about it or its plan. What
    /// is merged into it counts. What the PM does, and where it is moved to, does not.
    pub updated_at: String,
    pub item_id: Option<String>,
    pub milestone: Option<i64>,
    pub pinned: bool,
    pub built: bool,
    /// The idea it is part of now. It is not open while it is.
    pub merged_into: Option<String>,
    /// The idea the PM thinks is the same work.
    pub same_as: Option<String>,
    /// Every idea that is part of this one, whatever it was merged through.
    pub merged: Vec<Merged>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    pub id: String,
    pub title: String,
    pub original: String,
    pub origin: String,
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
    let mut found = rows(db, &sql, args, |r| {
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
            updated_at: String::new(),
            item_id: r.get("item_id")?,
            milestone: r.get("milestone")?,
            pinned: r.get("pinned")?,
            built: r.get("built")?,
            merged_into: r.get("merged_into")?,
            same_as: r.get("same_as")?,
            merged: vec![],
        })
    })?;
    for idea in &mut found {
        idea.merged = rows(
            db,
            "WITH RECURSIVE part(id) AS (SELECT id FROM ideas WHERE merged_into=?1 UNION SELECT i.id FROM ideas i JOIN part p ON i.merged_into=p.id)
             SELECT id,title,original,origin FROM ideas WHERE id IN part ORDER BY position",
            [&idea.id],
            |r| Ok(Merged { id: r.get(0)?, title: r.get(1)?, original: r.get(2)?, origin: r.get(3)? }),
        )?;
        idea.updated_at = db.query_row(
            "WITH RECURSIVE part(id) AS (SELECT ?1 UNION SELECT i.id FROM ideas i JOIN part p ON i.merged_into=p.id)
             SELECT MAX(at) FROM (
               SELECT created_at AS at FROM ideas WHERE id IN part
               UNION ALL SELECT created_at FROM messages WHERE role='user'
                 AND (target_id IN part OR target_id IN (SELECT id FROM roadmap_items WHERE idea_id IN part)))",
            [&idea.id],
            |r| r.get(0),
        )?;
    }
    Ok(found)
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
        tx.execute("UPDATE ideas SET status=?2 WHERE id=?1 AND merged_into IS NULL", [id, if open { "inbox" } else { "rejected" }])?;
        let action = if open { "brought back" } else { "rejected" };
        log_decision(&tx, Decision { target: id, authority: "founder", action, ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    /// Makes one idea part of another, which keeps its own name and plan. Nothing is
    /// lost: the words of both reach the PM and the coding agent, and `split_idea`
    /// undoes it. Only `inbox::merge` may call this: it knows what the coding agent has.
    pub(crate) fn merge_idea(&self, product_id: &str, id: &str, into: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let open = |id: &str| -> Result<Idea> {
            load(&tx, "WHERE i.id=?1 AND i.status='inbox'", [id])?
                .pop()
                .filter(|i| !i.built)
                .ok_or_else(|| Error::user("One of these ideas is already built, set aside or merged, so nothing was changed."))
        };
        let (from, to) = (open(id)?, open(into)?);
        if from.id == to.id {
            return Err(Error::user("An idea cannot be merged into itself."));
        }
        tx.execute("UPDATE ideas SET status='rejected', merged_into=?2, same_as=NULL WHERE id=?1", [id, into])?;
        tx.execute("UPDATE ideas SET same_as=NULL WHERE id=?1 AND same_as=?2", [into, id])?;
        // Otherwise the PM could withdraw its idea and take the founder's with it.
        if from.is_founders() && !to.is_founders() {
            tx.execute("UPDATE ideas SET liked=1 WHERE id=?1", [into])?;
        }
        roadmap::take_place(&tx, id, into)?;
        roadmap::question(&tx, into, &format!("\"{}\" was merged into it: {}", from.title, from.original))?;
        log_decision(&tx, Decision { target: id, authority: "founder", action: "merged", after: Some(into.into()), ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    /// Makes a merged idea stand alone again, with its own words and plan and whatever
    /// had been merged into it. Merging only hid its item, so that is back as well. If
    /// the founder had placed it, it is where they put it. If not, a review since then
    /// has taken it out of its milestone, and the next one places it. The idea it was
    /// part of stays where it is.
    pub fn split_idea(&self, product_id: &str, id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (title, whole): (String, Option<String>) = tx.query_row(
            "WITH RECURSIVE up(id) AS (SELECT merged_into FROM ideas WHERE id=?1 UNION SELECT i.merged_into FROM ideas i JOIN up u ON i.id=u.id)
             SELECT title, (SELECT i.id FROM ideas i JOIN up u ON i.id=u.id WHERE i.merged_into IS NULL) FROM ideas WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let Some(whole) = whole else { return Err(Error::user("That idea already stands alone.")) };
        tx.execute("UPDATE ideas SET status='inbox', merged_into=NULL WHERE id=?1", [id])?;
        roadmap::question(&tx, &whole, &format!("\"{title}\" was split out of it."))?;
        log_decision(&tx, Decision { target: id, authority: "founder", action: "split out", before: Some(whole), ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    /// What the founder said about an idea, its plan and everything that is part of it.
    pub fn said_of(&self, product_id: &str, idea: &Idea) -> Result<Vec<String>> {
        let db = self.product_db(product_id)?;
        let mut said = vec![];
        for id in std::iter::once(&idea.id).chain(idea.merged.iter().map(|m| &m.id)) {
            said.extend(self.said(product_id, id)?);
            for item in rows(&db, "SELECT id FROM roadmap_items WHERE idea_id=?1 ORDER BY created_at, id", [id], |r| r.get::<_, String>(0))? {
                said.extend(self.said(product_id, &item)?);
            }
        }
        Ok(said)
    }
}
