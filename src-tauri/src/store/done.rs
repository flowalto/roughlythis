//! Taking finished work off the list. What counts as finished is settled here, and not
//! by the PM's word for it: an idea goes only if every part of it was done by a commit
//! that is on GitHub.

use super::{Decision, Idea, Store, ideas, log_decision, new_id};
use crate::error::Result;
use crate::repos::Commit;
use rusqlite::{TransactionBehavior, params};
use serde::Deserialize;

/// How many ideas one look may take off the list, so the founder can check them.
const MAX_DONE: usize = 8;

#[derive(Debug, Clone, Deserialize)]
pub struct Finished {
    pub ideas: Vec<Claim>,
}

/// What the PM makes of one idea.
#[derive(Debug, Clone, Deserialize)]
pub struct Claim {
    pub id: String,
    pub parts: Vec<Part>,
    pub why: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Part {
    pub asked: String,
    pub done: bool,
    pub commits: Vec<String>,
}

fn named<'a>(commits: &'a [Commit], id: &str) -> Option<&'a Commit> {
    commits.iter().find(|c| id.len() >= 7 && c.id.starts_with(id))
}

impl Finished {
    /// What is wrong with this answer, in words the PM can act on.
    pub fn problems(&self, open: &[Idea], commits: &[Commit]) -> Vec<String> {
        let mut found = vec![];
        for claim in &self.ideas {
            if !open.iter().any(|i| i.id == claim.id) {
                found.push(format!("There is no open idea with the id {}.", claim.id));
            }
            for part in claim.parts.iter().filter(|p| p.done) {
                if part.commits.is_empty() {
                    found.push(format!("No commit is named for \"{}\" in {}.", part.asked, claim.id));
                }
                found.extend(part.commits.iter().filter(|c| named(commits, c).is_none()).map(|c| format!("{c} is not one of the commits.")));
            }
        }
        found
    }
}

impl Claim {
    /// The commits that finished it, if it is finished: every part is done by commits
    /// that are really there, and at least one of them is new.
    fn proof<'a>(&self, commits: &'a [Commit]) -> Option<Vec<&'a Commit>> {
        let mut proof = vec![];
        for part in &self.parts {
            if !part.done || part.commits.is_empty() {
                return None;
            }
            for id in &part.commits {
                proof.push(named(commits, id)?);
            }
        }
        proof.iter().any(|c| c.new).then_some(proof)
    }
}

impl Store {
    /// Takes the ideas that are finished off the list and returns their names. What is
    /// open is read again here, so anything the founder did meanwhile stands. `tips` is
    /// how far each source was looked at. That is recorded together with the result, and
    /// not at all if there was more than one look may take, so the next look goes on.
    pub fn take_off(&self, product_id: &str, finished: &Finished, commits: &[Commit], tips: &[(String, String)]) -> Result<Vec<String>> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let open = ideas::load(&tx, "WHERE i.status='inbox'", [])?;
        let (mut taken, mut more): (Vec<&Idea>, bool) = (vec![], false);
        for claim in &finished.ideas {
            let Some(idea) = open.iter().find(|i| i.id == claim.id && !i.built && !taken.iter().any(|t| t.id == i.id)) else { continue };
            let Some(newest) = claim.proof(commits).and_then(|proof| proof.into_iter().max_by_key(|c| c.at)) else { continue };
            // The founder said it was not built. What was there by then does not change that.
            let refused: Option<i64> =
                tx.query_row("SELECT MAX(CAST(strftime('%s',not_built_at) AS INTEGER)) FROM roadmap_items WHERE idea_id=?1", [&idea.id], |r| r.get(0))?;
            if refused.is_some_and(|at| newest.at <= at) {
                continue;
            }
            if taken.len() == MAX_DONE {
                more = true;
                break;
            }
            if idea.item_id.is_none() {
                tx.execute(
                    "INSERT INTO roadmap_items (id,idea_id,title,position,created_at)
                     VALUES (?1,?2,?3,(SELECT COALESCE(MAX(position),0)+1 FROM roadmap_items),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                    [&new_id("rmp"), &idea.id, &idea.title],
                )?;
            }
            tx.execute(
                "UPDATE roadmap_items SET built_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'), built_why=?2, built_commit=?3, built_seen=0, not_built_at=NULL
                 WHERE idea_id=?1 AND built_at IS NULL",
                params![idea.id, claim.why, newest.id],
            )?;
            log_decision(&tx, Decision { target: &idea.id, authority: "pm", action: "marked done", after: Some(newest.id.clone()), reason: &claim.why, ..Default::default() })?;
            taken.push(idea);
        }
        for (source, tip) in tips {
            tx.execute(
                "UPDATE sources SET checked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'), checked_commit=CASE WHEN ?3 THEN checked_commit ELSE ?2 END WHERE id=?1",
                params![source, tip, more],
            )?;
        }
        tx.commit()?;
        Ok(taken.into_iter().map(|i| i.title.clone()).collect())
    }

    /// The founder has seen what the PM took off the list.
    pub fn seen_done(&self, product_id: &str) -> Result<()> {
        self.product_db(product_id)?.execute("UPDATE roadmap_items SET built_seen=1 WHERE built_seen=0", [])?;
        Ok(())
    }
}
