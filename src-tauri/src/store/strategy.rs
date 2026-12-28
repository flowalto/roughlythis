use super::{Decision, Store, log_decision, new_id, rows};
use crate::error::{Error, Result};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Priority {
    pub id: String,
    pub title: String,
    pub beneficiary: String,
    pub test: String,
    pub tradeoff: String,
    pub rationale: String,
    pub status: String,
    pub revision: i64,
}

/// What the PM may propose or the founder may edit.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriorityDraft {
    pub title: String,
    pub beneficiary: String,
    pub test: String,
    pub tradeoff: String,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Strategy {
    pub name: String,
    pub description: String,
    pub overview: String,
    pub priorities: Vec<Priority>,
    /// Titles the founder turned down, so they are not suggested again.
    pub dismissed: Vec<String>,
}

pub(crate) fn priorities(db: &Connection) -> Result<Vec<Priority>> {
    rows(
        db,
        "SELECT * FROM priorities WHERE status<>'dismissed' ORDER BY status, position",
        [],
        |r| {
            Ok(Priority {
                id: r.get("id")?,
                title: r.get("title")?,
                beneficiary: r.get("beneficiary")?,
                test: r.get("test")?,
                tradeoff: r.get("tradeoff")?,
                rationale: r.get("rationale")?,
                status: r.get("status")?,
                revision: r.get("revision")?,
            })
        },
    )
}

fn insert(db: &Connection, draft: &PriorityDraft, status: &str) -> Result<String> {
    let id = new_id("pri");
    db.execute(
        "INSERT INTO priorities (id,title,beneficiary,test,tradeoff,rationale,status,position,approved_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,(SELECT COALESCE(MAX(position),0)+1 FROM priorities),
                 CASE WHEN ?7='approved' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)",
        params![id, draft.title.trim(), draft.beneficiary, draft.test, draft.tradeoff, draft.rationale, status],
    )?;
    Ok(id)
}

impl Store {
    pub fn strategy(&self, product_id: &str) -> Result<Strategy> {
        let db = self.product_db(product_id)?;
        let (name, description, overview) = db.query_row(
            "SELECT name,description,overview FROM product",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let dismissed = rows(&db, "SELECT title FROM priorities WHERE status='dismissed' ORDER BY position", [], |r| r.get(0))?;
        Ok(Strategy { name, description, overview, priorities: priorities(&db)?, dismissed })
    }

    /// Replaces undecided proposals. Approved priorities are the founder's and are
    /// never touched; a proposal repeating an approved or dismissed one is dropped.
    pub fn propose_priorities(&self, product_id: &str, drafts: &[PriorityDraft]) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        tx.execute("DELETE FROM priorities WHERE status='proposed'", [])?;
        for draft in drafts {
            let decided: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM priorities WHERE title=?1 COLLATE NOCASE)",
                [draft.title.trim()],
                |r| r.get(0),
            )?;
            if !decided && !draft.title.trim().is_empty() {
                insert(&tx, draft, "proposed")?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Founder only. `edited` lets them approve in their own words.
    pub fn decide_priority(
        &self,
        product_id: &str,
        id: &str,
        base_revision: i64,
        approve: bool,
        edited: Option<&PriorityDraft>,
    ) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let before: String = tx
            .query_row("SELECT title FROM priorities WHERE id=?1 AND revision=?2", params![id, base_revision], |r| r.get(0))
            .map_err(|_| Error::user("That priority changed since you opened it. Review it again."))?;
        if let Some(e) = edited {
            if e.title.trim().is_empty() {
                return Err(Error::user("A priority needs a title."));
            }
            tx.execute(
                "UPDATE priorities SET title=?2,beneficiary=?3,test=?4,tradeoff=?5 WHERE id=?1",
                params![id, e.title.trim(), e.beneficiary, e.test, e.tradeoff],
            )?;
        }
        let status = if approve { "approved" } else { "dismissed" };
        tx.execute(
            "UPDATE priorities SET status=?2, revision=revision+1,
                approved_at=CASE WHEN ?2='approved' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END WHERE id=?1",
            params![id, status],
        )?;
        let after: String = tx.query_row("SELECT title FROM priorities WHERE id=?1", [id], |r| r.get(0))?;
        log_decision(&tx, Decision {
            target: id,
            revision: Some(base_revision + 1),
            authority: "founder",
            action: status,
            before: Some(before),
            after: Some(after),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_priority(&self, product_id: &str, draft: &PriorityDraft) -> Result<String> {
        if draft.title.trim().is_empty() {
            return Err(Error::user("A priority needs a title."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let id = insert(&tx, draft, "approved")?;
        log_decision(&tx, Decision {
            target: &id,
            revision: Some(1),
            authority: "founder",
            action: "approved",
            after: Some(draft.title.clone()),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(id)
    }
}
