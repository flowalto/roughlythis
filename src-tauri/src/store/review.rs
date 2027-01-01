//! The PM's judgement of every idea at once, and the plan that follows from it.
//! What the founder decided always outlasts it.

use super::{Decision, Idea, Store, ideas, log_decision, new_id, roadmap, rows};
use crate::error::Result;
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_PM_IDEAS: usize = 5;
pub const MAX_MILESTONES: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reason {
    pub basis: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Judged {
    /// An existing idea, or `new_...` for one the PM is adding.
    pub id: String,
    pub title: String,
    pub take: String,
    pub reasons: Vec<Reason>,
    pub against: String,
    pub size: String,
    pub record_ids: Vec<String>,
    /// Another idea in this answer, or an open one, that is the same work.
    #[serde(default)]
    pub same_as: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FounderTask {
    pub title: String,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMilestone {
    pub title: String,
    pub proof: String,
    pub idea_ids: Vec<String>,
    pub founder_tasks: Vec<FounderTask>,
}

/// `ideas` is in order of worth, best first: the order is the ranking.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Review {
    pub headline: String,
    pub ideas: Vec<Judged>,
    pub milestones: Vec<PlannedMilestone>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Milestone {
    pub position: i64,
    pub title: String,
    pub proof: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub headline: String,
    pub reviewed_at: Option<String>,
    pub milestones: Vec<Milestone>,
}

impl Review {
    /// What is wrong with this answer, in words the PM can act on. `asked` are the
    /// ideas it was told to judge; missing some is worth one more try, not a failure.
    pub fn problems(&self, open: &[Idea], asked: &[String], last_try: bool) -> Vec<String> {
        let mut found = vec![];
        let mut judged = BTreeSet::new();
        let mut own = 0;
        for i in &self.ideas {
            if !judged.insert(i.id.as_str()) {
                found.push(format!("Idea {} is judged twice.", i.id));
            }
            match open.iter().find(|o| o.id == i.id) {
                Some(o) if o.is_founders() => {}
                Some(_) => own += 1,
                None if i.id.starts_with("new_") => own += 1,
                None => found.push(format!("There is no open idea with the id {}.", i.id)),
            }
        }
        if own > MAX_PM_IDEAS {
            found.push(format!("{own} ideas of your own. Keep the best {MAX_PM_IDEAS}."));
        }
        if !last_try {
            found.extend(asked.iter().filter(|id| !judged.contains(id.as_str())).map(|id| format!("Idea {id} was not judged.")));
        }
        let mut planned = BTreeSet::new();
        for id in self.milestones.iter().flat_map(|m| &m.idea_ids) {
            if !planned.insert(id.as_str()) {
                found.push(format!("Idea {id} is planned twice."));
            }
            if !judged.contains(id.as_str()) && !open.iter().any(|o| &o.id == id) {
                found.push(format!("A milestone includes an unknown idea: {id}."));
            }
        }
        found
    }
}

impl Store {
    pub fn today(&self, product_id: &str) -> Result<String> {
        Ok(self.product_db(product_id)?.query_row("SELECT date('now','localtime')", [], |r| r.get(0))?)
    }

    /// To the millisecond, so that times sort in the order things happened.
    pub fn now(&self, product_id: &str) -> Result<String> {
        Ok(self.product_db(product_id)?.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))?)
    }

    pub fn board(&self, product_id: &str) -> Result<Board> {
        let db = self.product_db(product_id)?;
        let (headline, reviewed_at) = db.query_row("SELECT headline,reviewed_at FROM product", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let milestones = rows(&db, "SELECT * FROM milestones ORDER BY position", [], |r| {
            Ok(Milestone { position: r.get("position")?, title: r.get("title")?, proof: r.get("proof")? })
        })?;
        Ok(Board { headline, reviewed_at, milestones })
    }

    /// Applies a checked review, or none of it. Everything is read again here, so
    /// whatever the founder did while the PM was thinking still stands: ideas set
    /// aside stay aside, placed work stays placed, in the founder's order, and built
    /// work is not touched.
    pub fn apply_review(&self, product_id: &str, review: &Review, because: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = ideas::load(&tx, "WHERE i.status='inbox' ORDER BY i.rank IS NULL, i.rank, i.position", [])?;
        let held = roadmap::held(&tx)?;

        // The PM's own ideas it no longer stands behind.
        for old in before.iter().filter(|i| !i.is_founders() && !i.pinned && !i.built) {
            if !review.ideas.iter().any(|j| j.id == old.id) {
                tx.execute("UPDATE ideas SET status='rejected' WHERE id=?1", [&old.id])?;
                log_decision(&tx, Decision { target: &old.id, authority: "pm", action: "withdrew its idea", reason: because, ..Default::default() })?;
            }
        }

        // Answer id to stored id, without the ones set aside meanwhile.
        let mut stored: Vec<(&str, String)> = vec![];
        for judged in &review.ideas {
            let id = if judged.id.starts_with("new_") {
                let id = new_id("ide");
                tx.execute(
                    "INSERT INTO ideas (id,original,origin,title,status,position,created_at)
                     VALUES (?1,?2,'pm',?2,'inbox',(SELECT COALESCE(MAX(position),0)+1 FROM ideas),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                    [&id, &judged.title],
                )?;
                id
            } else if before.iter().any(|i| i.id == judged.id) {
                judged.id.clone()
            } else {
                continue;
            };
            tx.execute(
                "UPDATE ideas SET title=?2,take=?3,reasons=?4,against=?5,size=?6,investigated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
                params![id, judged.title, judged.take, serde_json::to_string(&judged.reasons)?, judged.against, judged.size],
            )?;
            tx.execute("DELETE FROM idea_records WHERE idea_id=?1", [&id])?;
            for record in &judged.record_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO idea_records (idea_id,record_id)
                     SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM features WHERE id=?2 UNION ALL SELECT 1 FROM screens WHERE id=?2 UNION ALL SELECT 1 FROM journeys WHERE id=?2)",
                    [&id, record],
                )?;
            }
            stored.push((&judged.id, id));
        }
        // Only a suggestion, so one that makes no sense is dropped without a fuss. Two
        // ideas never name each other.
        for (_, id) in &stored {
            tx.execute("UPDATE ideas SET same_as=NULL WHERE id=?1", [id])?;
        }
        for (judged, id) in &stored {
            let named = review.ideas.iter().find(|j| j.id == *judged).and_then(|j| j.same_as.as_deref());
            let other = named.and_then(|n| stored.iter().find(|(answer, _)| *answer == n).map(|(_, id)| id).or_else(|| before.iter().find(|i| i.id == n).map(|i| &i.id)));
            tx.execute(
                "UPDATE ideas SET same_as=(SELECT id FROM ideas WHERE id=?2 AND id<>?1 AND status='inbox' AND same_as IS NOT ?1) WHERE id=?1",
                params![id, other],
            )?;
        }
        // Ideas left out of a large review keep their order, after the ones in it.
        let rest = before.iter().filter(|i| i.rank.is_some() && !i.built && !stored.iter().any(|(_, id)| *id == i.id)).map(|i| &i.id);
        for (rank, id) in stored.iter().map(|(_, id)| id).chain(rest).enumerate() {
            tx.execute("UPDATE ideas SET rank=?2 WHERE id=?1", params![id, rank as i64 + 1])?;
        }

        tx.execute("DELETE FROM milestones", [])?;
        tx.execute("DELETE FROM roadmap_items WHERE kind='founder' AND pinned=0 AND built_at IS NULL", [])?;
        tx.execute("UPDATE roadmap_items SET milestone=NULL WHERE pinned=0 AND built_at IS NULL", [])?;
        let mut planned = vec![];
        for (index, m) in review.milestones.iter().enumerate() {
            let index = index as i64;
            let mut here = vec![];
            tx.execute("INSERT INTO milestones (position,title,proof) VALUES (?1,?2,?3)", params![index, m.title, m.proof])?;
            for wanted in &m.idea_ids {
                let known = stored.iter().find(|(answer, _)| answer == wanted).map(|(_, id)| id.as_str());
                let Some(id) = known.or_else(|| before.iter().find(|i| i.id == *wanted).map(|i| i.id.as_str())) else { continue };
                let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM roadmap_items WHERE idea_id=?1)", [id], |r| r.get(0))?;
                if exists {
                    let moved = rows(
                        &tx,
                        "UPDATE roadmap_items SET milestone=?2 WHERE idea_id=?1 AND pinned=0 AND built_at IS NULL RETURNING id",
                        params![id, index],
                        |r| r.get(0),
                    )?;
                    here.extend(moved.into_iter().map(|item| (item, true)));
                } else {
                    let item = new_id("rmp");
                    tx.execute(
                        "INSERT INTO roadmap_items (id,idea_id,title,milestone,position,created_at)
                         SELECT ?1,id,title,?3,0,strftime('%Y-%m-%dT%H:%M:%fZ','now') FROM ideas WHERE id=?2",
                        params![item, id, index],
                    )?;
                    here.push((item, true));
                }
            }
            for task in &m.founder_tasks {
                let item = new_id("rmp");
                // A task the founder has done or placed is not handed to them again.
                let added = tx.execute(
                    "INSERT INTO roadmap_items (id,kind,title,note,milestone,position,created_at)
                     SELECT ?1,'founder',?2,?3,?4,0,strftime('%Y-%m-%dT%H:%M:%fZ','now')
                     WHERE NOT EXISTS(SELECT 1 FROM roadmap_items WHERE kind='founder' AND title=?2 COLLATE NOCASE)",
                    params![item, task.title, task.note, index],
                )?;
                if added > 0 {
                    here.push((item, false));
                }
            }
            planned.push(here);
        }
        // The plan may now have fewer milestones than when something was placed or built.
        tx.execute("UPDATE roadmap_items SET milestone=?1 WHERE milestone>?1", [review.milestones.len() as i64 - 1])?;
        roadmap::arrange(&tx, &held, planned)?;
        tx.execute("UPDATE product SET headline=?1, reviewed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')", [&review.headline])?;
        let product: String = tx.query_row("SELECT id FROM product", [], |r| r.get(0))?;
        log_decision(&tx, Decision {
            target: &product,
            authority: "pm",
            action: "reviewed",
            after: Some(serde_json::to_string(review)?),
            reason: because,
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }
}
