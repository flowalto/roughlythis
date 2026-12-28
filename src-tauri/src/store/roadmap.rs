use super::{Decision, Store, log_decision, new_id, rows};
use crate::error::{Error, Result};
use crate::frames::{self, Frame};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

const LANES: &[&str] = &["now", "next", "later", "done"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Story {
    pub story: String,
    pub failure_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Handoff {
    pub id: String,
    pub prompt: String,
    pub roadmap_revision: i64,
    pub copied_at: Option<String>,
    /// The plan moved on after this prompt was written.
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadmapItem {
    pub id: String,
    pub title: String,
    pub outcome: String,
    pub scope: String,
    pub exclusions: String,
    pub risks: String,
    pub success_check: String,
    pub lane: String,
    pub position: i64,
    pub plan_status: String,
    pub needs_review: Option<String>,
    pub error: Option<String>,
    pub revision: i64,
    pub stories: Vec<Story>,
    pub frames: Vec<Frame>,
    pub handoff: Option<Handoff>,
    pub recommendation_ids: Vec<String>,
    pub idea_ids: Vec<String>,
}

/// The PM's draft. Edits reuse it so there is one validated way to write a plan.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub title: String,
    pub outcome: String,
    pub scope: String,
    pub exclusions: String,
    pub risks: String,
    pub success_check: String,
    pub stories: Vec<Story>,
    pub frames: Vec<Frame>,
    pub prompt: String,
}

fn load(db: &Connection, clause: &str, args: impl rusqlite::Params) -> Result<Vec<RoadmapItem>> {
    let mut found = rows(db, &format!("SELECT * FROM roadmap_items {clause}"), args, |r| {
        Ok(RoadmapItem {
            id: r.get("id")?,
            title: r.get("title")?,
            outcome: r.get("outcome")?,
            scope: r.get("scope")?,
            exclusions: r.get("exclusions")?,
            risks: r.get("risks")?,
            success_check: r.get("success_check")?,
            lane: r.get("lane")?,
            position: r.get("position")?,
            plan_status: r.get("plan_status")?,
            needs_review: r.get("needs_review")?,
            error: r.get("error")?,
            revision: r.get("revision")?,
            stories: vec![],
            frames: vec![],
            handoff: None,
            recommendation_ids: vec![],
            idea_ids: vec![],
        })
    })?;
    for item in &mut found {
        item.stories = rows(db, "SELECT story,failure_path FROM stories WHERE roadmap_id=?1 ORDER BY position", [&item.id], |r| {
            Ok(Story { story: r.get(0)?, failure_path: r.get(1)? })
        })?;
        item.frames = rows(db, "SELECT body FROM frames WHERE roadmap_id=?1 ORDER BY position", [&item.id], |r| r.get::<_, String>(0))?
            .iter()
            .map(|body| Ok(serde_json::from_str(body)?))
            .collect::<Result<_>>()?;
        item.handoff = db
            .query_row("SELECT * FROM handoffs WHERE roadmap_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 1", [&item.id], |r| {
                let at: i64 = r.get("roadmap_revision")?;
                Ok(Handoff {
                    id: r.get("id")?,
                    prompt: r.get("prompt")?,
                    roadmap_revision: at,
                    copied_at: r.get("copied_at")?,
                    stale: at != item.revision || item.needs_review.is_some(),
                })
            })
            .optional()?;
        item.recommendation_ids =
            rows(db, "SELECT recommendation_id FROM roadmap_recommendations WHERE roadmap_id=?1", [&item.id], |r| r.get(0))?;
        item.idea_ids = rows(
            db,
            "SELECT DISTINCT r.idea_id FROM roadmap_recommendations rr JOIN recommendations r ON r.id=rr.recommendation_id WHERE rr.roadmap_id=?1",
            [&item.id],
            |r| r.get(0),
        )?;
    }
    Ok(found)
}

fn check_revision(tx: &Transaction<'_>, id: &str, base: i64) -> Result<()> {
    let current: Option<i64> = tx.query_row("SELECT revision FROM roadmap_items WHERE id=?1", [id], |r| r.get(0)).optional()?;
    if current != Some(base) {
        return Err(Error::user("This plan changed before the answer arrived, so nothing was overwritten. Try again."));
    }
    Ok(())
}

fn write_handoff(tx: &Transaction<'_>, item: &str, revision: i64, prompt: &str) -> Result<String> {
    let id = new_id("hof");
    tx.execute(
        "INSERT INTO handoffs (id,roadmap_id,roadmap_revision,prompt,created_at) VALUES (?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![id, item, revision, prompt],
    )?;
    Ok(id)
}

impl Store {
    pub fn roadmap(&self, product_id: &str) -> Result<Vec<RoadmapItem>> {
        load(&self.product_db(product_id)?, "ORDER BY position", [])
    }

    pub fn roadmap_item(&self, product_id: &str, id: &str) -> Result<RoadmapItem> {
        load(&self.product_db(product_id)?, "WHERE id=?1", [id])?
            .pop()
            .ok_or_else(|| Error::user("That roadmap item no longer exists."))
    }

    /// Accepts a recommendation and gives it a roadmap item. Accepting twice returns
    /// the item it already has. Sibling recommendations stay open.
    pub fn add_to_roadmap(&self, product_id: &str, recommendation_id: &str) -> Result<String> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let linked: Option<String> = tx
            .query_row("SELECT roadmap_id FROM roadmap_recommendations WHERE recommendation_id=?1", [recommendation_id], |r| r.get(0))
            .optional()?;
        if let Some(id) = linked {
            return Ok(id);
        }
        let (title, summary, rationale): (String, String, String) = tx
            .query_row("SELECT title,summary,rationale FROM recommendations WHERE id=?1 AND status='open'", [recommendation_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| Error::user("That recommendation has been replaced or already decided."))?;
        let id = new_id("rmp");
        tx.execute(
            "INSERT INTO roadmap_items (id,title,outcome,lane,position,created_at)
             VALUES (?1,?2,?3,'next',(SELECT COALESCE(MAX(position),0)+1 FROM roadmap_items WHERE lane='next'),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            [&id, &title, &summary],
        )?;
        tx.execute("INSERT INTO roadmap_recommendations (roadmap_id,recommendation_id) VALUES (?1,?2)", [id.as_str(), recommendation_id])?;
        tx.execute("UPDATE recommendations SET status='accepted' WHERE id=?1", [recommendation_id])?;
        log_decision(&tx, Decision {
            target: recommendation_id,
            authority: "founder",
            action: "accepted onto roadmap",
            after: Some(id.clone()),
            reason: &rationale,
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(id)
    }

    pub fn move_roadmap_item(&self, product_id: &str, id: &str, lane: &str, index: usize) -> Result<()> {
        if !LANES.contains(&lane) {
            return Err(Error::user("Unknown lane."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let mut column: Vec<String> =
            rows(&tx, "SELECT id FROM roadmap_items WHERE lane=?1 AND id<>?2 ORDER BY position", [lane, id], |r| r.get(0))?;
        column.insert(index.min(column.len()), id.into());
        tx.execute("UPDATE roadmap_items SET lane=?2 WHERE id=?1", [id, lane])?;
        for (position, item) in column.iter().enumerate() {
            tx.execute("UPDATE roadmap_items SET position=?2 WHERE id=?1", params![item, position as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Returns the revision the draft is anchored to.
    pub fn begin_plan(&self, product_id: &str, id: &str) -> Result<i64> {
        let db = self.product_db(product_id)?;
        if db.execute("UPDATE roadmap_items SET plan_status='drafting', error=NULL WHERE id=?1 AND plan_status<>'drafting'", [id])? == 0 {
            return Err(Error::user("This plan is already being drafted."));
        }
        Ok(db.query_row("SELECT revision FROM roadmap_items WHERE id=?1", [id], |r| r.get(0))?)
    }

    pub fn fail_plan(&self, product_id: &str, id: &str, error: &str) -> Result<()> {
        // An earlier good plan stays usable.
        self.product_db(product_id)?.execute(
            "UPDATE roadmap_items SET error=?2, plan_status=CASE WHEN EXISTS(SELECT 1 FROM stories WHERE roadmap_id=?1) THEN 'ready' ELSE 'failed' END
             WHERE id=?1 AND plan_status='drafting'",
            [id, error],
        )?;
        Ok(())
    }

    pub fn save_plan(&self, product_id: &str, id: &str, base_revision: i64, plan: &Plan) -> Result<()> {
        frames::validate(&plan.frames)?;
        if plan.stories.is_empty() || plan.prompt.trim().is_empty() {
            return Err(Error::user("The draft came back without a story or a prompt."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        check_revision(&tx, id, base_revision)?;
        tx.execute(
            "UPDATE roadmap_items SET title=?2,outcome=?3,scope=?4,exclusions=?5,risks=?6,success_check=?7,
               plan_status='ready',error=NULL,needs_review=NULL,revision=revision+1 WHERE id=?1",
            params![id, plan.title, plan.outcome, plan.scope, plan.exclusions, plan.risks, plan.success_check],
        )?;
        tx.execute("DELETE FROM stories WHERE roadmap_id=?1", [id])?;
        for (i, s) in plan.stories.iter().enumerate() {
            tx.execute(
                "INSERT INTO stories (id,roadmap_id,position,story,failure_path) VALUES (?1,?2,?3,?4,?5)",
                params![new_id("sto"), id, i as i64, s.story, s.failure_path],
            )?;
        }
        tx.execute("DELETE FROM frames WHERE roadmap_id=?1", [id])?;
        for (i, f) in plan.frames.iter().enumerate() {
            tx.execute(
                "INSERT INTO frames (roadmap_id,key,position,body) VALUES (?1,?2,?3,?4)",
                params![id, f.key, i as i64, serde_json::to_string(f)?],
            )?;
        }
        write_handoff(&tx, id, base_revision + 1, &plan.prompt)?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces only the named frames. Everything else, including the old prompt,
    /// is preserved; the prompt then reads as stale until it is redrafted.
    pub fn revise_frames(&self, product_id: &str, id: &str, base_revision: i64, revised: &[Frame], prompt: Option<&str>, reason: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        check_revision(&tx, id, base_revision)?;
        for f in revised {
            let body = serde_json::to_string(f)?;
            let hit = tx.execute("UPDATE frames SET body=?3, revision=revision+1 WHERE roadmap_id=?1 AND key=?2", [id, &f.key, &body])?;
            if hit == 0 {
                tx.execute(
                    "INSERT INTO frames (roadmap_id,key,position,body)
                     VALUES (?1,?2,(SELECT COALESCE(MAX(position),-1)+1 FROM frames WHERE roadmap_id=?1),?3)",
                    [id, &f.key, &body],
                )?;
            }
        }
        let all: Vec<Frame> = rows(&tx, "SELECT body FROM frames WHERE roadmap_id=?1 ORDER BY position", [id], |r| r.get::<_, String>(0))?
            .iter()
            .map(|b| Ok(serde_json::from_str(b)?))
            .collect::<Result<_>>()?;
        frames::validate(&all)?;
        tx.execute("UPDATE roadmap_items SET revision=revision+1 WHERE id=?1", [id])?;
        if let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) {
            write_handoff(&tx, id, base_revision + 1, prompt)?;
        }
        log_decision(&tx, Decision {
            target: id,
            revision: Some(base_revision + 1),
            authority: "founder",
            action: "flow revised",
            after: Some(revised.iter().map(|f| f.key.as_str()).collect::<Vec<_>>().join(", ")),
            reason,
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }

    /// The founder's own wording, saved against the plan as it stands now.
    pub fn edit_prompt(&self, product_id: &str, id: &str, base_revision: i64, prompt: &str) -> Result<()> {
        if prompt.trim().is_empty() {
            return Err(Error::user("The prompt cannot be empty."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        check_revision(&tx, id, base_revision)?;
        write_handoff(&tx, id, base_revision, prompt)?;
        tx.commit()?;
        Ok(())
    }

    /// Copied is only copied. It says nothing about the work being done. Text edited
    /// before copying becomes the current prompt, so the record is what the coding
    /// agent received. It keeps its plan revision: copying is not reviewing.
    pub fn mark_copied(&self, product_id: &str, handoff_id: &str, copied: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let (item, revision, saved): (String, i64, String) =
            tx.query_row("SELECT roadmap_id,roadmap_revision,prompt FROM handoffs WHERE id=?1", [handoff_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let id = if copied == saved { handoff_id.to_string() } else { write_handoff(&tx, &item, revision, copied)? };
        tx.execute("UPDATE handoffs SET copied_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// The founder looked at the flagged change and the decision stands.
    pub fn clear_review(&self, product_id: &str, record_id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let why: Option<String> = match record_id.split('_').next() {
            Some("ide") => {
                let why = tx.query_row("SELECT needs_review FROM ideas WHERE id=?1", [record_id], |r| r.get(0))?;
                tx.execute("UPDATE ideas SET needs_review=NULL WHERE id=?1", [record_id])?;
                tx.execute("UPDATE recommendations SET needs_review=NULL WHERE idea_id=?1", [record_id])?;
                why
            }
            Some("rmp") => {
                let why = tx.query_row("SELECT needs_review FROM roadmap_items WHERE id=?1", [record_id], |r| r.get(0))?;
                tx.execute("UPDATE roadmap_items SET needs_review=NULL WHERE id=?1", [record_id])?;
                why
            }
            _ => return Err(Error::user("Nothing to review there.")),
        };
        if let Some(why) = why {
            log_decision(&tx, Decision { target: record_id, authority: "founder", action: "reviewed, still stands", reason: &why, ..Default::default() })?;
        }
        tx.commit()?;
        Ok(())
    }
}
