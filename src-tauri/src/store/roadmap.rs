use super::{Decision, Store, json_col, log_decision, new_id, rows};
use crate::error::{Error, Result};
use crate::frames::{self, Frame};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    /// `build` for the coding agent, `founder` for something only the founder can do.
    pub kind: String,
    pub idea_id: Option<String>,
    pub title: String,
    pub note: String,
    pub size: String,
    pub milestone: Option<i64>,
    pub pinned: bool,
    pub built_at: Option<String>,
    /// Why the PM says it is built, and the commit that finished it.
    pub built_why: String,
    pub built_commit: Option<String>,
    /// False while the founder has not seen that the PM took it off the list.
    pub built_seen: bool,
    pub not_built_at: Option<String>,
    pub story: String,
    pub builds: Value,
    pub worked_if: String,
    pub stop_if: String,
    pub files: Value,
    pub risk: String,
    pub plan_status: String,
    pub needs_review: Option<String>,
    pub error: Option<String>,
    pub revision: i64,
    pub frames: Vec<Frame>,
    pub handoff: Option<Handoff>,
}

/// Where an item was last left for the coding agent. How far it has got is for
/// `inbox::find` to say.
#[derive(Debug)]
pub struct Sent {
    pub item: String,
    pub folder: String,
    pub at: String,
    /// The plan or the prompt changed after it was sent.
    pub changed: bool,
}

/// One prompt as it was left for the coding agent, and the directory it is in.
pub struct Left<'a> {
    pub handoff: &'a str,
    pub prompt: &'a str,
    pub folder: &'a str,
}

/// The PM's draft of one item.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub story: String,
    pub builds: Vec<String>,
    pub worked_if: String,
    pub stop_if: String,
    pub files: Vec<String>,
    pub risk: String,
    pub frames: Vec<Frame>,
    pub prompt: String,
}

/// An item goes by its idea's name. Its stored title is for one without an idea, and for
/// several items of one idea, built or not, which only their own titles tell apart.
fn load(db: &Connection, clause: &str, args: impl rusqlite::Params) -> Result<Vec<RoadmapItem>> {
    let sql = format!(
        "SELECT m.*, COALESCE(i.size,'') AS size,
                CASE WHEN (SELECT COUNT(*) FROM roadmap_items WHERE idea_id=i.id)=1 THEN i.title ELSE m.title END AS name
         FROM roadmap_items m LEFT JOIN ideas i ON i.id=m.idea_id {clause}"
    );
    let mut found = rows(db, &sql, args, |r| {
        Ok(RoadmapItem {
            id: r.get("id")?,
            kind: r.get("kind")?,
            idea_id: r.get("idea_id")?,
            title: r.get("name")?,
            note: r.get("note")?,
            size: r.get("size")?,
            milestone: r.get("milestone")?,
            pinned: r.get("pinned")?,
            built_at: r.get("built_at")?,
            built_why: r.get("built_why")?,
            built_commit: r.get("built_commit")?,
            built_seen: r.get("built_seen")?,
            not_built_at: r.get("not_built_at")?,
            story: r.get("story")?,
            builds: json_col(r, "builds")?,
            worked_if: r.get("worked_if")?,
            stop_if: r.get("stop_if")?,
            files: json_col(r, "files")?,
            risk: r.get("risks")?,
            plan_status: r.get("plan_status")?,
            needs_review: r.get("needs_review")?,
            error: r.get("error")?,
            revision: r.get("revision")?,
            frames: vec![],
            handoff: None,
        })
    })?;
    for item in &mut found {
        item.frames = frames_of(db, &item.id)?;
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
    }
    Ok(found)
}

fn frames_of(db: &Connection, item: &str) -> Result<Vec<Frame>> {
    rows(db, "SELECT body FROM frames WHERE roadmap_id=?1 ORDER BY position", [item], |r| r.get::<_, String>(0))?
        .iter()
        .map(|body| Ok(serde_json::from_str(body)?))
        .collect()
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

/// Writes the order of the whole plan. Nothing else sets a position that lasts, so
/// two items never share one.
fn number(tx: &Transaction<'_>, order: &[String]) -> Result<()> {
    for (position, id) in order.iter().enumerate() {
        tx.execute("UPDATE roadmap_items SET position=?2 WHERE id=?1", params![id, position as i64])?;
    }
    Ok(())
}

/// Gives an idea that is not in a milestone the place of one that is, so that merging
/// them does not drop the work from the plan.
pub(super) fn take_place(tx: &Transaction<'_>, from: &str, to: &str) -> Result<()> {
    let first = |idea: &str| {
        tx.query_row(
            "SELECT id, milestone, pinned FROM roadmap_items WHERE idea_id=?1 AND built_at IS NULL ORDER BY milestone IS NULL, position, created_at LIMIT 1",
            [idea],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, bool>(2)?)),
        )
        .optional()
    };
    let Some((left, Some(milestone), pinned)) = first(from)? else { return Ok(()) };
    let item = match first(to)? {
        Some((_, Some(_), _)) => return Ok(()),
        Some((item, None, _)) => item,
        None => {
            let item = new_id("rmp");
            tx.execute(
                "INSERT INTO roadmap_items (id,idea_id,title,position,created_at) SELECT ?1,id,title,0,strftime('%Y-%m-%dT%H:%M:%fZ','now') FROM ideas WHERE id=?2",
                [item.as_str(), to],
            )?;
            item
        }
    };
    tx.execute("UPDATE roadmap_items SET milestone=?2, pinned=?3 WHERE id=?1", params![item, milestone, pinned])?;
    let mut order: Vec<String> = rows(tx, "SELECT id FROM roadmap_items WHERE id<>?1 ORDER BY position, created_at", [&item], |r| r.get(0))?;
    let at = order.iter().position(|i| *i == left).unwrap_or(order.len());
    order.insert(at, item);
    number(tx, &order)
}

/// Asks whether an idea's plan still fits, if it has one. Its prompt reads as out of
/// date until the founder redrafts it or says that it stands.
pub(super) fn question(tx: &Transaction<'_>, idea: &str, why: &str) -> Result<()> {
    tx.execute("UPDATE roadmap_items SET needs_review=?2 WHERE idea_id=?1 AND built_at IS NULL AND plan_status='ready'", [idea, why])?;
    Ok(())
}

/// An item a review may not move:the founder placed it, or it is built.
pub(super) struct Held {
    id: String,
    milestone: i64,
    /// Ideas still to build before it in its milestone. Only what is in Up next
    /// counts, so nothing hidden there can push the founder's first one down.
    ahead: usize,
    counts: bool,
}

/// What holds its place in each milestone, in order. Read before a review changes anything.
pub(super) fn held(tx: &Transaction<'_>) -> Result<Vec<Held>> {
    let all = rows(
        tx,
        "SELECT m.id, m.milestone, m.pinned OR m.built_at IS NOT NULL, m.built_at IS NULL AND COALESCE(i.status='inbox',0)
         FROM roadmap_items m LEFT JOIN ideas i ON i.id=m.idea_id WHERE m.milestone IS NOT NULL ORDER BY m.milestone, m.position, m.created_at",
        [],
        |r| Ok((Held { id: r.get(0)?, milestone: r.get(1)?, ahead: 0, counts: r.get(3)? }, r.get::<_, bool>(2)?)),
    )?;
    let (mut found, mut milestone, mut ahead) = (vec![], None, 0);
    for (item, stays) in all {
        if milestone != Some(item.milestone) {
            (milestone, ahead) = (Some(item.milestone), 0);
        }
        let counts = item.counts as usize;
        if stays {
            found.push(Held { ahead, ..item });
        }
        ahead += counts;
    }
    Ok(found)
}

/// Orders the plan after a review. `planned` is what the review itself put in each
/// milestone, never anything held, and whether each is an idea rather than a founder
/// task. It fills in around what is held, which keeps its order and as many ideas ahead
/// of it as before, or goes last if there are fewer. A milestone that is gone leaves
/// what it held at the end of the last one.
pub(super) fn arrange(tx: &Transaction<'_>, held: &[Held], planned: Vec<Vec<(String, bool)>>) -> Result<()> {
    let last = planned.len() as i64 - 1;
    let mut order: Vec<String> = vec![];
    for (index, planned) in planned.into_iter().enumerate() {
        let index = index as i64;
        let mut rest = planned.into_iter();
        let mut ahead = 0;
        for h in held.iter().filter(|h| h.milestone.min(last) == index) {
            let wanted = if h.milestone == index { h.ahead } else { usize::MAX };
            while ahead < wanted && let Some((id, counts)) = rest.next() {
                ahead += counts as usize;
                order.push(id);
            }
            ahead += h.counts as usize;
            order.push(h.id.clone());
        }
        order.extend(rest.map(|(id, _)| id));
    }
    let others: Vec<String> = rows(tx, "SELECT id FROM roadmap_items ORDER BY position, created_at", [], |r| r.get(0))?;
    let others: Vec<String> = others.into_iter().filter(|id| !order.contains(id)).collect();
    order.extend(others);
    number(tx, &order)
}

impl Store {
    /// Everything on the plan, in order. Work for an idea that was set aside is
    /// left out until the idea comes back.
    pub fn roadmap(&self, product_id: &str) -> Result<Vec<RoadmapItem>> {
        load(&self.product_db(product_id)?, "WHERE m.built_at IS NOT NULL OR i.id IS NULL OR i.status='inbox' ORDER BY m.position, m.created_at", [])
    }

    pub fn roadmap_item(&self, product_id: &str, id: &str) -> Result<RoadmapItem> {
        load(&self.product_db(product_id)?, "WHERE m.id=?1", [id])?
            .pop()
            .ok_or_else(|| Error::user("That plan item no longer exists."))
    }

    /// The founder decides when an idea or an item happens. It stays there through
    /// later reviews. `milestone` None is not now; `before` is the item it goes in
    /// front of, or None for last.
    pub fn place(&self, product_id: &str, id: &str, milestone: Option<i64>, before: Option<&str>) -> Result<String> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(m) = milestone {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM milestones WHERE position=?1)", [m], |r| r.get(0))?;
            if !exists {
                return Err(Error::user("That milestone is no longer in the plan."));
            }
        }
        let item: Option<String> = tx
            .query_row("SELECT id FROM roadmap_items WHERE (id=?1 OR idea_id=?1) AND built_at IS NULL ORDER BY created_at, id LIMIT 1", [id], |r| r.get(0))
            .optional()?;
        let item = match item {
            Some(item) => item,
            None => {
                let new = new_id("rmp");
                let added = tx.execute(
                    "INSERT INTO roadmap_items (id,idea_id,title,position,created_at)
                     SELECT ?1,id,title,0,strftime('%Y-%m-%dT%H:%M:%fZ','now') FROM ideas
                     WHERE id=?2 AND NOT EXISTS(SELECT 1 FROM roadmap_items WHERE idea_id=?2)",
                    [new.as_str(), id],
                )?;
                if added == 0 {
                    return Err(Error::user("That is already built, or no longer exists."));
                }
                new
            }
        };
        tx.execute("UPDATE roadmap_items SET milestone=?2, pinned=1 WHERE id=?1", params![item, milestone])?;
        let mut order: Vec<String> = rows(&tx, "SELECT id FROM roadmap_items WHERE id<>?1 ORDER BY position, created_at", [&item], |r| r.get(0))?;
        let at = before.and_then(|b| order.iter().position(|i| i == b)).unwrap_or(order.len());
        order.insert(at, item.clone());
        number(&tx, &order)?;
        let after = milestone.map_or("not now".into(), |m| format!("milestone {}", m + 1));
        log_decision(&tx, Decision { target: &item, authority: "founder", action: "placed", after: Some(after), ..Default::default() })?;
        tx.commit()?;
        Ok(item)
    }

    /// Hands the timing back to the PM, from its next review.
    pub fn unpin(&self, product_id: &str, id: &str) -> Result<()> {
        self.product_db(product_id)?.execute("UPDATE roadmap_items SET pinned=0 WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn set_built(&self, product_id: &str, id: &str, built: bool) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        tx.execute(
            "UPDATE roadmap_items SET built_at=CASE WHEN ?2 THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END, built_why='', built_commit=NULL, built_seen=1,
                    not_built_at=CASE WHEN ?2 THEN NULL ELSE strftime('%Y-%m-%dT%H:%M:%fZ','now') END WHERE id=?1",
            params![id, built],
        )?;
        let action = if built { "marked done" } else { "marked not done" };
        log_decision(&tx, Decision { target: id, authority: "founder", action, ..Default::default() })?;
        tx.commit()?;
        Ok(())
    }

    /// Returns the revision the draft is anchored to.
    pub fn begin_plan(&self, product_id: &str, id: &str) -> Result<i64> {
        let db = self.product_db(product_id)?;
        if db.execute("UPDATE roadmap_items SET plan_status='drafting', error=NULL WHERE id=?1 AND kind='build' AND plan_status<>'drafting'", [id])? == 0 {
            return Err(Error::user("This is already being drafted."));
        }
        Ok(db.query_row("SELECT revision FROM roadmap_items WHERE id=?1", [id], |r| r.get(0))?)
    }

    pub fn fail_plan(&self, product_id: &str, id: &str, error: &str) -> Result<()> {
        // An earlier good plan stays usable.
        self.product_db(product_id)?.execute(
            "UPDATE roadmap_items SET error=?2, plan_status=CASE WHEN story<>'' THEN 'ready' ELSE 'failed' END WHERE id=?1 AND plan_status='drafting'",
            [id, error],
        )?;
        Ok(())
    }

    pub fn save_plan(&self, product_id: &str, id: &str, base_revision: i64, plan: &Plan) -> Result<()> {
        frames::validate(&plan.frames)?;
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        check_revision(&tx, id, base_revision)?;
        tx.execute(
            "UPDATE roadmap_items SET story=?2,builds=?3,worked_if=?4,stop_if=?5,files=?6,risks=?7,
               plan_status='ready',error=NULL,needs_review=NULL,revision=revision+1 WHERE id=?1",
            params![
                id,
                plan.story,
                serde_json::to_string(&plan.builds)?,
                plan.worked_if,
                plan.stop_if,
                serde_json::to_string(&plan.files)?,
                plan.risk
            ],
        )?;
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
        frames::validate(&frames_of(&tx, id)?)?;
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

    /// Records what was left for the coding agent, all of it or none. Like copying, it
    /// keeps the text that was sent and says nothing about the work being done. It also
    /// places the item where it is, so that no review drops or moves work under way.
    pub fn mark_sent(&self, product_id: &str, left: &[Left<'_>], at: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for Left { handoff, prompt, folder } in left {
            let (item, revision, saved): (String, i64, String) =
                tx.query_row("SELECT roadmap_id,roadmap_revision,prompt FROM handoffs WHERE id=?1", [handoff], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let id = if *prompt == saved { handoff.to_string() } else { write_handoff(&tx, &item, revision, prompt)? };
            tx.execute("UPDATE handoffs SET folder=?2, sent_at=?3 WHERE id=?1", [id.as_str(), folder, at])?;
            let placed = tx.execute(
                "UPDATE roadmap_items SET pinned=1 WHERE id=?1 AND (idea_id IS NULL OR EXISTS(SELECT 1 FROM ideas WHERE id=idea_id AND status='inbox'))",
                [&item],
            )?;
            if placed == 0 {
                return Err(Error::user("One of these is no longer in the plan, so nothing was sent."));
            }
            log_decision(&tx, Decision { target: &item, revision: Some(revision), authority: "founder", action: "sent to the coding agent", after: Some(folder.to_string()), ..Default::default() })?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The last thing sent for each item.
    pub fn sent(&self, product_id: &str) -> Result<Vec<Sent>> {
        rows(
            &self.product_db(product_id)?,
            "SELECT h.roadmap_id, h.folder, h.sent_at,
                    h.roadmap_revision<>m.revision OR h.id<>(SELECT id FROM handoffs WHERE roadmap_id=m.id ORDER BY created_at DESC, rowid DESC LIMIT 1)
             FROM roadmap_items m JOIN handoffs h ON h.id=(SELECT id FROM handoffs WHERE roadmap_id=m.id AND folder IS NOT NULL ORDER BY sent_at DESC LIMIT 1)",
            [],
            |r| Ok(Sent { item: r.get(0)?, folder: r.get(1)?, at: r.get(2)?, changed: r.get(3)? }),
        )
    }

    /// The founder looked at the flagged change and the plan stands.
    pub fn clear_review(&self, product_id: &str, id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let why: Option<String> = tx.query_row("SELECT needs_review FROM roadmap_items WHERE id=?1", [id], |r| r.get(0))?;
        if let Some(why) = why {
            tx.execute("UPDATE roadmap_items SET needs_review=NULL WHERE id=?1", [id])?;
            log_decision(&tx, Decision { target: id, authority: "founder", action: "reviewed, still stands", reason: &why, ..Default::default() })?;
        }
        tx.commit()?;
        Ok(())
    }
}
