use super::{Decision, Store, json_col, log_decision, new_id, rows};
use crate::error::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const STATUSES: &[&str] = &["inbox", "investigating", "recommended", "parked", "rejected"];
pub const CALLS: &[&str] = &["pursue", "narrow", "test", "defer", "decline"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    pub original: String,
    pub origin: String,
    pub title: String,
    pub problem: String,
    pub affected: String,
    pub existing: String,
    pub verdict: String,
    pub confidence: String,
    pub confidence_reason: String,
    pub findings: Value,
    pub assumptions: Value,
    pub options: Value,
    pub questions: Value,
    pub status: String,
    pub position: i64,
    pub needs_review: Option<String>,
    pub error: Option<String>,
    pub revision: i64,
    pub created_at: String,
    pub investigated_at: Option<String>,
    pub recommendations: Vec<Recommendation>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub id: String,
    pub origin: String,
    pub title: String,
    /// The PM's call. The founder's, if any, sits beside it.
    pub call: String,
    pub founder_call: Option<String>,
    pub founder_reason: String,
    pub summary: String,
    pub rationale: String,
    pub ux: String,
    pub objection: String,
    pub displaces: String,
    pub priority_id: Option<String>,
    pub reconsider: String,
    pub status: String,
    pub needs_review: Option<String>,
    pub record_ids: Vec<String>,
    pub roadmap_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub question: String,
    pub finding: String,
    pub basis: String,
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
    /// Absent on options recorded before the PM was asked to say.
    #[serde(default)]
    pub chosen: Option<bool>,
    #[serde(default)]
    pub why: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationDraft {
    pub title: String,
    pub call: String,
    pub summary: String,
    pub rationale: String,
    pub ux: String,
    pub objection: String,
    pub displaces: String,
    pub priority_id: Option<String>,
    pub reconsider: String,
    pub record_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Investigation {
    pub title: String,
    pub problem: String,
    pub affected: String,
    pub existing: String,
    pub verdict: String,
    pub confidence: String,
    pub confidence_reason: String,
    pub findings: Vec<Finding>,
    pub assumptions: Vec<String>,
    pub options: Vec<IdeaOption>,
    pub questions: Vec<String>,
    pub recommendations: Vec<RecommendationDraft>,
}

/// One completed investigation, kept after later ones replace its conclusions.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastInvestigation {
    pub id: String,
    pub prompted_by: String,
    pub activity: Value,
    /// The copy of each source that was read, and at which commit.
    pub sources: Value,
    pub result: Value,
    pub finished_at: String,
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
                origin: r.get("origin")?,
                title: r.get("title")?,
                call: r.get("call")?,
                founder_call: r.get("founder_call")?,
                founder_reason: r.get("founder_reason")?,
                summary: r.get("summary")?,
                rationale: r.get("rationale")?,
                ux: r.get("ux")?,
                objection: r.get("objection")?,
                displaces: r.get("displaces")?,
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
            affected: r.get("affected")?,
            existing: r.get("existing")?,
            verdict: r.get("verdict")?,
            confidence: r.get("confidence")?,
            confidence_reason: r.get("confidence_reason")?,
            findings: json_col(r, "evidence")?,
            assumptions: json_col(r, "assumptions")?,
            options: json_col(r, "options")?,
            questions: json_col(r, "questions")?,
            status: r.get("status")?,
            position: r.get("position")?,
            needs_review: r.get("needs_review")?,
            error: r.get("error")?,
            revision: r.get("revision")?,
            created_at: r.get("created_at")?,
            investigated_at: r.get("investigated_at")?,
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

fn link_record(tx: &Transaction<'_>, recommendation: &str, record: &str) -> Result<()> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM features WHERE id=?1 UNION ALL SELECT 1 FROM screens WHERE id=?1 UNION ALL SELECT 1 FROM journeys WHERE id=?1)",
        [record],
        |x| x.get(0),
    )?;
    if !exists {
        return Err(Error::user(format!("The recommendation cited an unknown product record: {record}.")));
    }
    tx.execute("INSERT OR IGNORE INTO recommendation_records (recommendation_id,record_id) VALUES (?1,?2)", [recommendation, record])?;
    Ok(())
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

    /// Newest first.
    pub fn investigations(&self, product_id: &str, idea_id: &str) -> Result<Vec<PastInvestigation>> {
        rows(
            &self.product_db(product_id)?,
            "SELECT * FROM investigations WHERE idea_id=?1 ORDER BY finished_at DESC, rowid DESC",
            [idea_id],
            |r| {
                Ok(PastInvestigation {
                    id: r.get("id")?,
                    prompted_by: r.get("prompted_by")?,
                    activity: json_col(r, "activity")?,
                    sources: json_col(r, "sources")?,
                    result: json_col(r, "result")?,
                    finished_at: r.get("finished_at")?,
                })
            },
        )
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
        // An idea with earlier recommendations goes back to showing them.
        self.product_db(product_id)?.execute(
            "UPDATE ideas SET error=?2, status=CASE WHEN status<>'investigating' THEN status
               WHEN EXISTS(SELECT 1 FROM recommendations WHERE idea_id=?1 AND status<>'superseded') THEN 'recommended' ELSE 'inbox' END
             WHERE id=?1",
            [id, error],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_investigation(
        &self,
        product_id: &str,
        id: &str,
        base_revision: i64,
        prompted_by: &str,
        activity: &[String],
        sources: &[String],
        found: &Investigation,
    ) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current: Option<i64> = tx.query_row("SELECT revision FROM ideas WHERE id=?1", [id], |r| r.get(0)).optional()?;
        if current != Some(base_revision) {
            return Err(Error::user("You changed this idea while it was being investigated, so the result was not applied. Investigate again."));
        }
        // Accepted, rejected and overruled calls are the founder's. Only undecided
        // ones are replaced.
        tx.execute("UPDATE recommendations SET status='superseded' WHERE idea_id=?1 AND status='open' AND founder_call IS NULL", [id])?;
        for (position, r) in found.recommendations.iter().enumerate() {
            let settled: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM recommendations WHERE idea_id=?1 AND status<>'superseded' AND title=?2 COLLATE NOCASE)",
                [id, r.title.trim()],
                |x| x.get(0),
            )?;
            if settled {
                continue;
            }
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
                "INSERT INTO recommendations (id,idea_id,position,title,call,summary,rationale,ux,objection,displaces,priority_id,reconsider,created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![
                    rec_id, id, position as i64, r.title.trim(), r.call, r.summary, r.rationale, r.ux, r.objection, r.displaces, r.priority_id,
                    r.reconsider
                ],
            )?;
            for record in &r.record_ids {
                link_record(&tx, &rec_id, record)?;
            }
        }
        // If the founder moved the idea meanwhile, their status stands.
        tx.execute(
            "UPDATE ideas SET title=?2,problem=?3,existing=?4,verdict=?5,evidence=?6,options=?7,questions=?8,
               affected=?9,confidence=?10,confidence_reason=?11,assumptions=?12,investigated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
               status=CASE WHEN status='investigating' THEN 'recommended' ELSE status END,
               needs_review=NULL, error=NULL, revision=revision+1 WHERE id=?1",
            params![
                id,
                found.title,
                found.problem,
                found.existing,
                found.verdict,
                serde_json::to_string(&found.findings)?,
                serde_json::to_string(&found.options)?,
                serde_json::to_string(&found.questions)?,
                found.affected,
                found.confidence,
                found.confidence_reason,
                serde_json::to_string(&found.assumptions)?
            ],
        )?;
        tx.execute(
            "INSERT INTO investigations (id,idea_id,prompted_by,activity,sources,result,finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![
                new_id("inv"),
                id,
                prompted_by,
                serde_json::to_string(activity)?,
                serde_json::to_string(sources)?,
                serde_json::to_string(found)?
            ],
        )?;
        log_decision(&tx, Decision {
            target: id,
            revision: Some(base_revision + 1),
            authority: "pm",
            action: "investigated",
            after: Some(found.verdict.clone()),
            reason: prompted_by,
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

    /// Founder's arrangement: put `id` in `status` at `index` within that status.
    pub fn move_idea(&self, product_id: &str, id: &str, status: &str, index: usize) -> Result<()> {
        if !STATUSES.contains(&status) {
            return Err(Error::user("Unknown status."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let mut group: Vec<String> =
            rows(&tx, "SELECT id FROM ideas WHERE status=?1 AND id<>?2 ORDER BY position", [status, id], |r| r.get(0))?;
        group.insert(index.min(group.len()), id.into());
        tx.execute("UPDATE ideas SET status=?2 WHERE id=?1", [id, status])?;
        for (position, idea) in group.iter().enumerate() {
            tx.execute("UPDATE ideas SET position=?2 WHERE id=?1", params![idea, position as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The founder's call, laid over the PM's. `None` withdraws it.
    pub fn override_recommendation(&self, product_id: &str, id: &str, call: Option<&str>, reason: &str) -> Result<()> {
        if call.is_some_and(|c| !CALLS.contains(&c)) {
            return Err(Error::user("Unknown call."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let (pm, before, origin): (String, Option<String>, String) = tx
            .query_row("SELECT call,founder_call,origin FROM recommendations WHERE id=?1 AND status='open'", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| Error::user("That recommendation has already been accepted, rejected or replaced."))?;
        if origin == "founder" && call.is_none() {
            return Err(Error::user("This one is yours. Reject it if you no longer want it."));
        }
        tx.execute("UPDATE recommendations SET founder_call=?2, founder_reason=?3 WHERE id=?1", params![id, call, reason.trim()])?;
        log_decision(&tx, Decision {
            target: id,
            authority: "founder",
            action: if call.is_some() { "overruled the PM" } else { "override withdrawn" },
            before: Some(before.unwrap_or(pm)),
            after: call.map(Into::into),
            reason: reason.trim(),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }

    pub fn reject_recommendation(&self, product_id: &str, id: &str, reason: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        if tx.execute("UPDATE recommendations SET status='rejected', founder_reason=?2 WHERE id=?1 AND status='open'", [id, reason.trim()])? == 0 {
            return Err(Error::user("That recommendation has already been decided."));
        }
        log_decision(&tx, Decision { target: id, authority: "founder", action: "rejected", reason: reason.trim(), ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    pub fn reopen_recommendation(&self, product_id: &str, id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        if tx.execute("UPDATE recommendations SET status='open', founder_reason='' WHERE id=?1 AND status='rejected'", [id])? == 0 {
            return Err(Error::user("Only a rejected recommendation can be reopened."));
        }
        log_decision(&tx, Decision { target: id, authority: "founder", action: "reopened", ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    /// "Do this instead": turns an option the PM passed over into the founder's own
    /// recommendation. It rests on the same product records as the PM's.
    pub fn choose_option(&self, product_id: &str, idea_id: &str, title: &str, reason: &str) -> Result<String> {
        let idea = self.idea(product_id, idea_id)?;
        let options: Vec<IdeaOption> = serde_json::from_value(idea.options)?;
        let option = options
            .iter()
            .find(|o| o.title == title)
            .ok_or_else(|| Error::user("That option was replaced by a newer investigation."))?;
        if let Some(existing) = idea.recommendations.iter().find(|r| r.title.eq_ignore_ascii_case(title.trim())) {
            return Ok(existing.id.clone());
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let id = new_id("rec");
        tx.execute(
            "INSERT INTO recommendations (id,idea_id,position,origin,title,call,founder_call,founder_reason,summary,rationale,objection,created_at)
             VALUES (?1,?2,-1,'founder',?3,'pursue','pursue',?4,?5,?6,?7,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, idea_id, option.title.trim(), reason.trim(), option.description, option.gains, option.costs],
        )?;
        for record in idea.recommendations.iter().flat_map(|r| &r.record_ids) {
            link_record(&tx, &id, record)?;
        }
        log_decision(&tx, Decision {
            target: &id,
            authority: "founder",
            action: "chose another option",
            after: Some(option.title.clone()),
            reason: reason.trim(),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(id)
    }
}
