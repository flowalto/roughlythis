use super::{Decision, Store, json_col, log_decision, new_id, rows};
use crate::error::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const STATUSES: &[&str] = &["inbox", "investigating", "recommended", "parked", "rejected"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    pub original: String,
    pub origin: String,
    pub title: String,
    pub problem: String,
    pub existing: String,
    pub verdict: String,
    pub evidence: Value,
    pub options: Value,
    pub questions: Value,
    pub status: String,
    pub position: i64,
    pub needs_review: Option<String>,
    pub error: Option<String>,
    pub revision: i64,
    pub created_at: String,
    pub recommendations: Vec<Recommendation>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub id: String,
    pub title: String,
    pub call: String,
    pub summary: String,
    pub rationale: String,
    pub ux: String,
    pub priority_id: Option<String>,
    pub reconsider: String,
    pub status: String,
    pub needs_review: Option<String>,
    pub record_ids: Vec<String>,
    pub roadmap_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub claim: String,
    pub stance: String,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaOption {
    pub title: String,
    pub description: String,
    pub gains: String,
    pub costs: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationDraft {
    pub title: String,
    pub call: String,
    pub summary: String,
    pub rationale: String,
    pub ux: String,
    pub priority_id: Option<String>,
    pub reconsider: String,
    pub record_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Investigation {
    pub title: String,
    pub problem: String,
    pub existing: String,
    pub verdict: String,
    pub evidence: Vec<Evidence>,
    pub options: Vec<IdeaOption>,
    pub questions: Vec<String>,
    pub recommendations: Vec<RecommendationDraft>,
}

fn recommendations(db: &Connection, idea_id: &str) -> Result<Vec<Recommendation>> {
    let mut found = rows(
        db,
        "SELECT r.*, (SELECT roadmap_id FROM roadmap_recommendations WHERE recommendation_id=r.id LIMIT 1) AS roadmap_id
         FROM recommendations r WHERE idea_id=?1 AND status<>'superseded' ORDER BY created_at, position",
        [idea_id],
        |r| {
            Ok(Recommendation {
                id: r.get("id")?,
                title: r.get("title")?,
                call: r.get("call")?,
                summary: r.get("summary")?,
                rationale: r.get("rationale")?,
                ux: r.get("ux")?,
                priority_id: r.get("priority_id")?,
                reconsider: r.get("reconsider")?,
                status: r.get("status")?,
                needs_review: r.get("needs_review")?,
                record_ids: vec![],
                roadmap_id: r.get("roadmap_id")?,
            })
        },
    )?;
    for rec in &mut found {
        rec.record_ids =
            rows(db, "SELECT record_id FROM recommendation_records WHERE recommendation_id=?1", [&rec.id], |r| r.get(0))?;
    }
    Ok(found)
}

fn load(db: &Connection, clause: &str, args: impl rusqlite::Params) -> Result<Vec<Idea>> {
    let mut found = rows(db, &format!("SELECT * FROM ideas {clause}"), args, |r| {
        Ok(Idea {
            id: r.get("id")?,
            original: r.get("original")?,
            origin: r.get("origin")?,
            title: r.get("title")?,
            problem: r.get("problem")?,
            existing: r.get("existing")?,
            verdict: r.get("verdict")?,
            evidence: json_col(r, "evidence")?,
            options: json_col(r, "options")?,
            questions: json_col(r, "questions")?,
            status: r.get("status")?,
            position: r.get("position")?,
            needs_review: r.get("needs_review")?,
            error: r.get("error")?,
            revision: r.get("revision")?,
            created_at: r.get("created_at")?,
            recommendations: vec![],
        })
    })?;
    for idea in &mut found {
        idea.recommendations = recommendations(db, &idea.id)?;
    }
    Ok(found)
}

fn short_title(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or(text).trim();
    if line.chars().count() <= 72 { line.into() } else { line.chars().take(71).chain(['…']).collect() }
}

impl Store {
    pub fn ideas(&self, product_id: &str) -> Result<Vec<Idea>> {
        load(&self.product_db(product_id)?, "ORDER BY position", [])
    }

    pub fn idea(&self, product_id: &str, id: &str) -> Result<Idea> {
        load(&self.product_db(product_id)?, "WHERE id=?1", [id])?
            .pop()
            .ok_or_else(|| Error::user("That idea no longer exists."))
    }

    /// Saves the founder's words before anything tries to interpret them.
    pub fn add_idea(&self, product_id: &str, original: &str, origin: &str) -> Result<String> {
        if original.trim().is_empty() {
            return Err(Error::user("Describe the problem, request or question first."));
        }
        let id = new_id("ide");
        self.product_db(product_id)?.execute(
            "INSERT INTO ideas (id,original,origin,title,status,position,created_at)
             VALUES (?1,?2,?3,?4,'inbox',(SELECT COALESCE(MIN(position),0)-1 FROM ideas),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, original, origin, short_title(original)],
        )?;
        Ok(id)
    }

    /// Returns the revision the investigation is anchored to.
    pub fn begin_investigation(&self, product_id: &str, id: &str) -> Result<i64> {
        let db = self.product_db(product_id)?;
        let started = db.execute("UPDATE ideas SET status='investigating', error=NULL WHERE id=?1 AND status<>'investigating'", [id])?;
        if started == 0 {
            return Err(Error::user("That idea is already being investigated."));
        }
        Ok(db.query_row("SELECT revision FROM ideas WHERE id=?1", [id], |r| r.get(0))?)
    }

    pub fn fail_investigation(&self, product_id: &str, id: &str, error: &str) -> Result<()> {
        // A card with earlier recommendations goes back to showing them.
        self.product_db(product_id)?.execute(
            "UPDATE ideas SET error=?2, status=CASE WHEN status<>'investigating' THEN status
               WHEN EXISTS(SELECT 1 FROM recommendations WHERE idea_id=?1 AND status<>'superseded') THEN 'recommended' ELSE 'inbox' END
             WHERE id=?1",
            [id, error],
        )?;
        Ok(())
    }

    pub fn finish_investigation(&self, product_id: &str, id: &str, base_revision: i64, found: &Investigation) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current: Option<i64> = tx.query_row("SELECT revision FROM ideas WHERE id=?1", [id], |r| r.get(0)).optional()?;
        if current != Some(base_revision) {
            return Err(Error::user("You changed this idea while it was being investigated, so the result was not applied. Investigate again."));
        }
        // Accepted and rejected calls are the founder's. Only undecided ones are replaced.
        tx.execute("UPDATE recommendations SET status='superseded' WHERE idea_id=?1 AND status='open'", [id])?;
        for (position, r) in found.recommendations.iter().enumerate() {
            if let Some(priority) = &r.priority_id {
                let approved: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM priorities WHERE id=?1 AND status='approved')",
                    [priority],
                    |x| x.get(0),
                )?;
                if !approved {
                    return Err(Error::user("The recommendation cited a priority you have not approved."));
                }
            }
            let rec_id = new_id("rec");
            tx.execute(
                "INSERT INTO recommendations (id,idea_id,position,title,call,summary,rationale,ux,priority_id,reconsider,created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![rec_id, id, position as i64, r.title, r.call, r.summary, r.rationale, r.ux, r.priority_id, r.reconsider],
            )?;
            for record in &r.record_ids {
                let exists: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM features WHERE id=?1 UNION ALL SELECT 1 FROM screens WHERE id=?1 UNION ALL SELECT 1 FROM journeys WHERE id=?1)",
                    [record],
                    |x| x.get(0),
                )?;
                if !exists {
                    return Err(Error::user(format!("The recommendation cited an unknown product record: {record}.")));
                }
                tx.execute("INSERT OR IGNORE INTO recommendation_records (recommendation_id,record_id) VALUES (?1,?2)", [&rec_id, record])?;
            }
        }
        // If the founder moved the card meanwhile, their column stands.
        tx.execute(
            "UPDATE ideas SET title=?2,problem=?3,existing=?4,verdict=?5,evidence=?6,options=?7,questions=?8,
               status=CASE WHEN status='investigating' THEN 'recommended' ELSE status END,
               needs_review=NULL, error=NULL, revision=revision+1 WHERE id=?1",
            params![
                id,
                found.title,
                found.problem,
                found.existing,
                found.verdict,
                serde_json::to_string(&found.evidence)?,
                serde_json::to_string(&found.options)?,
                serde_json::to_string(&found.questions)?
            ],
        )?;
        log_decision(&tx, Decision {
            target: id,
            revision: Some(base_revision + 1),
            authority: "pm",
            action: "investigated",
            after: Some(found.verdict.clone()),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }

    /// Rewrites the problem as understood; the original submission never changes.
    /// Returns the previous wording, which is what Undo sends back.
    pub fn set_idea_problem(&self, product_id: &str, id: &str, base_revision: i64, problem: &str, reason: &str) -> Result<String> {
        if problem.trim().is_empty() {
            return Err(Error::user("The problem statement cannot be empty."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let before: String = tx
            .query_row("SELECT problem FROM ideas WHERE id=?1 AND revision=?2", params![id, base_revision], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Error::user("This idea changed before the edit arrived, so nothing was overwritten. Try again."))?;
        tx.execute("UPDATE ideas SET problem=?2, revision=revision+1 WHERE id=?1", [id, problem.trim()])?;
        log_decision(&tx, Decision {
            target: id,
            revision: Some(base_revision + 1),
            authority: "founder",
            action: "problem reworded",
            before: Some(before.clone()),
            after: Some(problem.trim().into()),
            reason,
        })?;
        tx.commit()?;
        Ok(before)
    }

    /// Founder's arrangement: put `id` in `status` at `index` within that column.
    pub fn move_idea(&self, product_id: &str, id: &str, status: &str, index: usize) -> Result<()> {
        if !STATUSES.contains(&status) {
            return Err(Error::user("Unknown column."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let mut column: Vec<String> =
            rows(&tx, "SELECT id FROM ideas WHERE status=?1 AND id<>?2 ORDER BY position", [status, id], |r| r.get(0))?;
        column.insert(index.min(column.len()), id.into());
        tx.execute("UPDATE ideas SET status=?2 WHERE id=?1", [id, status])?;
        for (position, card) in column.iter().enumerate() {
            tx.execute("UPDATE ideas SET position=?2 WHERE id=?1", params![card, position as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn reject_recommendation(&self, product_id: &str, id: &str, reason: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        if tx.execute("UPDATE recommendations SET status='rejected' WHERE id=?1 AND status='open'", [id])? == 0 {
            return Err(Error::user("That recommendation has already been decided."));
        }
        log_decision(&tx, Decision { target: id, authority: "founder", action: "rejected", reason, ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }
}
