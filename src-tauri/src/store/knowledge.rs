//! What the product does today: sources, scans, observed records and the
//! founder's corrections laid over them.

use super::{Decision, Store, log_decision, new_id, rows};
use crate::error::{Error, Result};
use crate::repos::placeholder;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Path (forward slashes, relative to the source) -> content fingerprint.
pub type Manifest = BTreeMap<String, String>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub kind: String,
    /// Shown to the founder. Only `Repos::read` may treat it as a folder.
    pub path: String,
    pub purpose: String,
    /// "owner/name" on GitHub, when this source is there too.
    pub repo: Option<String>,
    /// GitHub branch to read or compare with. None means the default one.
    pub git_ref: Option<String>,
    /// Which copy the PM reads: "local" or "github".
    pub reads: String,
    /// Folders the founder left out.
    pub skip: Vec<String>,
    /// Where the coding agent works, and so where its inbox is. One source at most.
    pub main: bool,
    pub last_scan: Option<Scan>,
    /// When the baseline in use was taken; survives later failed scans.
    pub baseline_at: Option<String>,
    /// The last commit on GitHub that was looked at for finished work, and when.
    pub checked_commit: Option<String>,
    pub checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub id: String,
    pub status: String,
    /// The copy that was read: "local" or "github".
    pub reads: String,
    pub commit_sha: Option<String>,
    pub branch: Option<String>,
    pub dirty: bool,
    pub gaps: Vec<String>,
    pub changes: Vec<String>,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceRef {
    pub path: String,
    #[serde(default)]
    pub symbol: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    pub id: String,
    pub record_id: String,
    pub field: String,
    pub value: String,
    pub observed: String,
    pub reason: String,
    pub conflict: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub purpose: String,
    pub behaviour: String,
    pub audience: String,
    pub availability: String,
    pub refs: Vec<SourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiElement {
    pub kind: String,
    pub label: String,
    pub detail: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub route: String,
    pub purpose: String,
    pub audience: String,
    pub reached_from: String,
    pub elements: Vec<UiElement>,
    pub feature_ids: Vec<String>,
    pub refs: Vec<SourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JourneyStep {
    pub screen_id: Option<String>,
    pub action: String,
    pub result: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Journey {
    pub id: String,
    pub name: String,
    pub actor: String,
    pub goal: String,
    pub trigger: String,
    pub success: String,
    pub recovery: String,
    pub steps: Vec<JourneyStep>,
    pub refs: Vec<SourceRef>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Knowledge {
    pub overview: String,
    pub features: Vec<Feature>,
    pub screens: Vec<Screen>,
    pub journeys: Vec<Journey>,
    pub corrections: Vec<Correction>,
}

impl Knowledge {
    fn without_refs(mut self) -> Self {
        self.features.iter_mut().for_each(|f| f.refs.clear());
        self.screens.iter_mut().for_each(|s| s.refs.clear());
        self.journeys.iter_mut().for_each(|j| j.refs.clear());
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Retirement {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub record_id: String,
    pub field: String,
    pub explanation: String,
}

/// Claude's scan answer. Existing records keep their ids; new ones use `new_*`
/// placeholders that the store replaces with stable ids.
#[derive(Debug, Clone, Deserialize)]
pub struct ScanProposal {
    pub overview: Option<String>,
    pub features: Vec<Feature>,
    pub screens: Vec<Screen>,
    pub journeys: Vec<Journey>,
    pub retired: Vec<Retirement>,
    pub conflicts: Vec<Conflict>,
    pub changes: Vec<String>,
    pub gaps: Vec<String>,
}

/// Fields a founder may correct, per record type. Behaviour, routes, steps and
/// controls are observations: those are fixed by rescanning, not by decree.
fn correctable(record_id: &str) -> Option<(&'static str, &'static [&'static str])> {
    match record_id.split('_').next()? {
        "fea" => Some(("features", &["name", "purpose", "audience"])),
        "scr" => Some(("screens", &["name", "purpose", "audience"])),
        "jou" => Some(("journeys", &["name", "actor", "goal"])),
        _ => None,
    }
}

pub fn correctable_fields(record_id: &str) -> &'static [&'static str] {
    correctable(record_id).map_or(&[], |(_, fields)| fields)
}

fn refs(db: &Connection, record_id: &str) -> Result<Vec<SourceRef>> {
    rows(db, "SELECT path,symbol FROM source_refs WHERE record_id=?1 ORDER BY path,symbol", [record_id], |r| {
        Ok(SourceRef { path: r.get(0)?, symbol: r.get(1)? })
    })
}

fn corrections(db: &Connection) -> Result<Vec<Correction>> {
    rows(db, "SELECT * FROM corrections WHERE undone_at IS NULL ORDER BY created_at", [], |r| {
        Ok(Correction {
            id: r.get("id")?,
            record_id: r.get("record_id")?,
            field: r.get("field")?,
            value: r.get("value")?,
            observed: r.get("observed")?,
            reason: r.get("reason")?,
            conflict: r.get("conflict")?,
        })
    })
}

/// Records exactly as the scanner observed them, without corrections.
fn observed(db: &Connection) -> Result<Knowledge> {
    let mut features = rows(db, "SELECT * FROM features WHERE retired_at IS NULL ORDER BY rowid", [], |r| {
        Ok(Feature {
            id: r.get("id")?,
            parent_id: r.get("parent_id")?,
            name: r.get("name")?,
            purpose: r.get("purpose")?,
            behaviour: r.get("behaviour")?,
            audience: r.get("audience")?,
            availability: r.get("availability")?,
            refs: vec![],
        })
    })?;
    for f in &mut features {
        f.refs = refs(db, &f.id)?;
    }
    let mut screens = rows(db, "SELECT * FROM screens WHERE retired_at IS NULL ORDER BY rowid", [], |r| {
        Ok(Screen {
            id: r.get("id")?,
            parent_id: r.get("parent_id")?,
            name: r.get("name")?,
            route: r.get("route")?,
            purpose: r.get("purpose")?,
            audience: r.get("audience")?,
            reached_from: r.get("reached_from")?,
            elements: vec![],
            feature_ids: vec![],
            refs: vec![],
        })
    })?;
    for s in &mut screens {
        s.refs = refs(db, &s.id)?;
        s.elements = rows(db, "SELECT * FROM ui_elements WHERE screen_id=?1 ORDER BY position", [&s.id], |r| {
            Ok(UiElement {
                kind: r.get("kind")?,
                label: r.get("label")?,
                detail: r.get("detail")?,
                required: r.get("required")?,
            })
        })?;
        s.feature_ids = rows(
            db,
            "SELECT sf.feature_id FROM screen_features sf JOIN features f ON f.id=sf.feature_id
             WHERE sf.screen_id=?1 AND f.retired_at IS NULL ORDER BY sf.feature_id",
            [&s.id],
            |r| r.get(0),
        )?;
    }
    let mut journeys = rows(db, "SELECT * FROM journeys WHERE retired_at IS NULL ORDER BY rowid", [], |r| {
        Ok(Journey {
            id: r.get("id")?,
            name: r.get("name")?,
            actor: r.get("actor")?,
            goal: r.get("goal")?,
            trigger: r.get("trigger")?,
            success: r.get("success")?,
            recovery: r.get("recovery")?,
            steps: vec![],
            refs: vec![],
        })
    })?;
    for j in &mut journeys {
        j.refs = refs(db, &j.id)?;
        j.steps = rows(db, "SELECT * FROM journey_steps WHERE journey_id=?1 ORDER BY position", [&j.id], |r| {
            Ok(JourneyStep { screen_id: r.get("screen_id")?, action: r.get("action")?, result: r.get("result")? })
        })?;
    }
    Ok(Knowledge {
        overview: db.query_row("SELECT overview FROM product", [], |r| r.get(0))?,
        features,
        screens,
        journeys,
        corrections: corrections(db)?,
    })
}

fn overlay(knowledge: &mut Knowledge) {
    for c in &knowledge.corrections {
        let slot = match c.record_id.split('_').next() {
            Some("fea") => knowledge.features.iter_mut().find(|f| f.id == c.record_id).and_then(|f| match c.field.as_str() {
                "name" => Some(&mut f.name),
                "purpose" => Some(&mut f.purpose),
                "audience" => Some(&mut f.audience),
                _ => None,
            }),
            Some("scr") => knowledge.screens.iter_mut().find(|s| s.id == c.record_id).and_then(|s| match c.field.as_str() {
                "name" => Some(&mut s.name),
                "purpose" => Some(&mut s.purpose),
                "audience" => Some(&mut s.audience),
                _ => None,
            }),
            Some("jou") => knowledge.journeys.iter_mut().find(|j| j.id == c.record_id).and_then(|j| match c.field.as_str() {
                "name" => Some(&mut j.name),
                "actor" => Some(&mut j.actor),
                "goal" => Some(&mut j.goal),
                _ => None,
            }),
            _ => None,
        };
        if let Some(slot) = slot {
            *slot = c.value.clone();
        }
    }
}

fn read_scan(db: &Connection, id: &str) -> Result<Option<Scan>> {
    Ok(db
        .query_row("SELECT * FROM scans WHERE id=?1", [id], |r| {
            let list = |column: &str| -> rusqlite::Result<Vec<String>> {
                Ok(serde_json::from_str(&r.get::<_, String>(column)?).unwrap_or_default())
            };
            Ok(Scan {
                id: r.get("id")?,
                status: r.get("status")?,
                reads: r.get("reads")?,
                commit_sha: r.get("commit_sha")?,
                branch: r.get("branch")?,
                dirty: r.get("dirty")?,
                gaps: list("gaps")?,
                changes: list("changes")?,
                error: r.get("error")?,
                started_at: r.get("started_at")?,
                finished_at: r.get("finished_at")?,
            })
        })
        .optional()?)
}

fn find_repo<'a>(sources: &'a [Source], repo: &str) -> Option<&'a Source> {
    sources.iter().find(|s| s.repo.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(repo)))
}

/// Resolves `new_*` placeholders and rejects ids that were never handed out.
struct Ids {
    known: BTreeSet<String>,
    fresh: HashMap<String, String>,
}

impl Ids {
    fn admit(&mut self, given: &str, prefix: &str, same: Option<String>) -> Result<String> {
        if given.starts_with("new_") {
            if self.fresh.contains_key(given) {
                return Err(Error::user(format!("The scan used the placeholder {given} twice.")));
            }
            let id = same.unwrap_or_else(|| new_id(prefix));
            self.fresh.insert(given.into(), id.clone());
            Ok(id)
        } else if self.known.contains(given) && given.starts_with(&format!("{prefix}_")) {
            Ok(given.into())
        } else {
            Err(Error::user(format!("The scan referred to an unknown record: {given}.")))
        }
    }

    fn resolve(&self, given: &str, prefix: &str) -> Result<String> {
        let id = self.fresh.get(given).map_or(given, String::as_str);
        if id.starts_with(&format!("{prefix}_")) && (self.known.contains(id) || self.fresh.values().any(|v| v == id)) {
            Ok(id.into())
        } else {
            Err(Error::user(format!("The scan linked to an unknown record: {given}.")))
        }
    }

    fn resolve_opt(&self, given: Option<&String>, prefix: &str) -> Result<Option<String>> {
        given.map(|g| self.resolve(g, prefix)).transpose()
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn has_cycle<'a>(parents: impl Iterator<Item = (&'a String, &'a Option<String>)>) -> bool {
    let map: HashMap<&String, &Option<String>> = parents.collect();
    map.keys().any(|start| {
        let mut at = *start;
        for _ in 0..=map.len() {
            match map.get(at).and_then(|p| p.as_ref()) {
                Some(parent) => at = parent,
                None => return false,
            }
        }
        true
    })
}

fn write_refs(tx: &Transaction<'_>, source_id: &str, record_id: &str, refs: &[SourceRef]) -> Result<()> {
    // Only this source's references: the same feature may live in other repos too.
    tx.execute("DELETE FROM source_refs WHERE record_id=?1 AND source_id=?2", [record_id, source_id])?;
    for r in refs {
        tx.execute(
            "INSERT OR IGNORE INTO source_refs (record_id,source_id,path,symbol) VALUES (?1,?2,?3,?4)",
            params![record_id, source_id, r.path, r.symbol],
        )?;
    }
    Ok(())
}

impl Store {
    pub fn sources(&self, product_id: &str) -> Result<Vec<Source>> {
        let db = self.product_db(product_id)?;
        let found = rows(
            &db,
            "SELECT s.*, (SELECT id FROM scans WHERE source_id=s.id ORDER BY started_at DESC, rowid DESC LIMIT 1) AS last_scan_id,
                    (SELECT finished_at FROM scans WHERE id=s.baseline_scan_id) AS baseline_at,
                    EXISTS(SELECT 1 FROM product WHERE main_source=s.id) AS main
             FROM sources s ORDER BY s.created_at",
            [],
            |r| {
                Ok((
                    Source {
                        id: r.get("id")?,
                        kind: r.get("kind")?,
                        path: r.get("path")?,
                        purpose: r.get("purpose")?,
                        repo: r.get("repo")?,
                        git_ref: r.get("ref")?,
                        reads: r.get("reads")?,
                        skip: serde_json::from_str(&r.get::<_, String>("skip")?).unwrap_or_default(),
                        main: r.get("main")?,
                        last_scan: None,
                        baseline_at: r.get("baseline_at")?,
                        checked_commit: r.get("checked_commit")?,
                        checked_at: r.get("checked_at")?,
                    },
                    r.get::<_, Option<String>>("last_scan_id")?,
                ))
            },
        )?;
        found
            .into_iter()
            .map(|(mut source, scan_id)| {
                source.last_scan = scan_id.map(|id| read_scan(&db, &id)).transpose()?.flatten();
                Ok(source)
            })
            .collect()
    }

    pub fn source(&self, product_id: &str, id: &str) -> Result<Source> {
        self.sources(product_id)?.into_iter().find(|s| s.id == id).ok_or_else(|| Error::user("That source is no longer connected."))
    }

    /// Adds a folder. If its GitHub repository is already connected they become one
    /// source, which keeps its id and everything learned from it.
    pub fn add_source(&self, product_id: &str, kind: &str, path: &str, repo: Option<&str>) -> Result<String> {
        let known = self.sources(product_id)?;
        let db = self.product_db(product_id)?;
        if let Some(same) = known.iter().find(|s| s.path.eq_ignore_ascii_case(path)) {
            if let Some(repo) = repo {
                self.link_source(product_id, &same.id, repo)?;
            }
            return Ok(same.id.clone());
        }
        if let Some(twin) = repo.and_then(|repo| find_repo(&known, repo)) {
            let has_folder = !twin.path.eq_ignore_ascii_case(&placeholder(twin.repo.as_deref().unwrap_or_default()));
            if has_folder && std::path::Path::new(&twin.path).exists() {
                return Err(Error::user(format!(
                    "That is another copy of {}, which is already connected from {}. Reading both would count everything twice.",
                    twin.repo.as_deref().unwrap_or_default(),
                    twin.path
                )));
            }
            db.execute("UPDATE sources SET path=?2, reads='local' WHERE id=?1", params![twin.id, path])?;
            return Ok(twin.id.clone());
        }
        let id = new_id("src");
        db.execute(
            "INSERT INTO sources (id,kind,path,repo,created_at) VALUES (?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, kind, path, repo],
        )?;
        Ok(id)
    }

    /// Adds a GitHub repository, or finds the source it already belongs to.
    pub fn add_github_source(&self, product_id: &str, repo: &str) -> Result<String> {
        if let Some(twin) = find_repo(&self.sources(product_id)?, repo) {
            return Ok(twin.id.clone());
        }
        let id = new_id("src");
        self.product_db(product_id)?.execute(
            "INSERT INTO sources (id,kind,path,repo,reads,created_at) VALUES (?1,'git',?2,?3,'github',strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, placeholder(repo), repo],
        )?;
        Ok(id)
    }

    /// Records which GitHub repository a folder belongs to. If that repository was
    /// already connected on its own, the two stay apart rather than losing either.
    pub fn link_source(&self, product_id: &str, id: &str, repo: &str) -> Result<()> {
        if find_repo(&self.sources(product_id)?, repo).is_none() {
            self.product_db(product_id)?.execute("UPDATE sources SET repo=?2, ref=NULL WHERE id=?1", params![id, repo])?;
        }
        Ok(())
    }

    pub fn set_main_source(&self, product_id: &str, id: &str) -> Result<()> {
        self.product_db(product_id)?.execute("UPDATE product SET main_source=?1", [id])?;
        Ok(())
    }

    /// The founder's choices about how a source is read.
    pub fn set_source(&self, product_id: &str, id: &str, reads: &str, git_ref: Option<&str>, skip: &[String]) -> Result<()> {
        let source = self.source(product_id, id)?;
        let only_github = source.repo.as_deref().is_some_and(|repo| source.path == placeholder(repo));
        if (reads == "github" && source.repo.is_none()) || (reads == "local" && only_github) {
            return Err(Error::user("This source has only one copy to read."));
        }
        self.product_db(product_id)?.execute(
            "UPDATE sources SET reads=?2, ref=?3, skip=?4 WHERE id=?1",
            params![id, reads, git_ref, serde_json::to_string(skip)?],
        )?;
        Ok(())
    }

    /// Current truth: observations with the founder's corrections on top.
    pub fn knowledge(&self, product_id: &str) -> Result<Knowledge> {
        let mut found = observed(&self.product_db(product_id)?)?;
        overlay(&mut found);
        Ok(found)
    }

    pub fn observed_knowledge(&self, product_id: &str) -> Result<Knowledge> {
        observed(&self.product_db(product_id)?)
    }

    pub fn baseline(&self, product_id: &str, source_id: &str) -> Result<Option<Manifest>> {
        let db = self.product_db(product_id)?;
        let scanned: Option<String> = db.query_row("SELECT baseline_scan_id FROM sources WHERE id=?1", [source_id], |r| r.get(0))?;
        if scanned.is_none() {
            return Ok(None);
        }
        let files = rows(&db, "SELECT path,fingerprint FROM source_files WHERE source_id=?1", [source_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(Some(files.into_iter().collect()))
    }

    pub fn begin_scan(&self, product_id: &str, source: &Source, commit: Option<&str>, branch: Option<&str>, dirty: bool) -> Result<String> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM scans WHERE status='running')", [], |r| r.get(0))? {
            return Err(Error::user("A scan is already running for this product."));
        }
        let id = new_id("scn");
        tx.execute(
            "INSERT INTO scans (id,source_id,status,reads,commit_sha,branch,dirty,started_at)
             VALUES (?1,?2,'running',?3,?4,?5,?6,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, source.id, source.reads, commit, branch, dirty],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Records why a scan stopped. The last good baseline is left alone.
    pub fn end_scan(&self, product_id: &str, scan_id: &str, status: &str, error: &str) -> Result<()> {
        self.product_db(product_id)?.execute(
            "UPDATE scans SET status=?2, error=?3, finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND status='running'",
            params![scan_id, status, error],
        )?;
        Ok(())
    }

    /// Applies a scan and moves the baseline in one transaction, or does neither.
    pub fn commit_scan(
        &self,
        product_id: &str,
        source_id: &str,
        scan_id: &str,
        manifest: &Manifest,
        mut p: ScanProposal,
    ) -> Result<Vec<String>> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM scans WHERE id=?1 AND status='running')", [scan_id], |r| r.get(0))? {
            return Err(Error::Cancelled);
        }
        let before = observed(&tx)?;
        let old_manifest: Manifest = rows(&tx, "SELECT path,fingerprint FROM source_files WHERE source_id=?1", [source_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .into_iter()
        .collect();

        let mut ids = Ids {
            known: before
                .features
                .iter()
                .map(|f| f.id.clone())
                .chain(before.screens.iter().map(|s| s.id.clone()))
                .chain(before.journeys.iter().map(|j| j.id.clone()))
                .collect(),
            fresh: HashMap::new(),
        };

        // Ids first, links second: records may refer to each other in any order.
        // A "new" record that repeats an existing name is that record, not a duplicate.
        // Records already updated by id are spoken for and cannot be matched again.
        let mut claimed: BTreeSet<String> = p
            .features
            .iter()
            .map(|f| f.id.clone())
            .chain(p.screens.iter().map(|s| s.id.clone()))
            .chain(p.journeys.iter().map(|j| j.id.clone()))
            .collect();
        for f in &mut p.features {
            let same = before.features.iter().find(|b| same_name(&b.name, &f.name)).map(|b| b.id.clone()).filter(|id| claimed.insert(id.clone()));
            f.id = ids.admit(&f.id, "fea", same)?;
        }
        for s in &mut p.screens {
            let same = before
                .screens
                .iter()
                .find(|b| same_name(&b.name, &s.name) || (!s.route.is_empty() && b.route == s.route))
                .map(|b| b.id.clone())
                .filter(|id| claimed.insert(id.clone()));
            s.id = ids.admit(&s.id, "scr", same)?;
        }
        for j in &mut p.journeys {
            let same = before.journeys.iter().find(|b| same_name(&b.name, &j.name)).map(|b| b.id.clone()).filter(|id| claimed.insert(id.clone()));
            j.id = ids.admit(&j.id, "jou", same)?;
        }
        for f in &mut p.features {
            f.parent_id = ids.resolve_opt(f.parent_id.as_ref(), "fea")?;
        }
        for s in &mut p.screens {
            s.parent_id = ids.resolve_opt(s.parent_id.as_ref(), "scr")?;
            s.feature_ids = s.feature_ids.iter().map(|f| ids.resolve(f, "fea")).collect::<Result<BTreeSet<_>>>()?.into_iter().collect();
        }
        for j in &mut p.journeys {
            for step in &mut j.steps {
                step.screen_id = ids.resolve_opt(step.screen_id.as_ref(), "scr")?;
            }
        }
        let feature_parents: HashMap<String, Option<String>> = before
            .features
            .iter()
            .chain(&p.features)
            .map(|f| (f.id.clone(), f.parent_id.clone()))
            .collect();
        let screen_parents: HashMap<String, Option<String>> =
            before.screens.iter().chain(&p.screens).map(|s| (s.id.clone(), s.parent_id.clone())).collect();
        if has_cycle(feature_parents.iter()) || has_cycle(screen_parents.iter()) {
            return Err(Error::user("The scan returned a hierarchy that loops back on itself."));
        }

        // A reference must point at a file that was actually in the snapshot.
        let mut gaps = std::mem::take(&mut p.gaps);
        let mut clean = |refs: &mut Vec<SourceRef>, name: &str| {
            for r in refs.iter_mut() {
                r.path = r.path.replace('\\', "/").trim_start_matches("./").to_string();
            }
            refs.retain(|r| {
                let real = manifest.contains_key(&r.path);
                if !real {
                    gaps.push(format!("{name}: dropped a reference to {} because it is not in the scanned files.", r.path));
                }
                real
            });
            refs.sort();
            refs.dedup();
        };
        p.features.iter_mut().for_each(|f| clean(&mut f.refs, &f.name));
        p.screens.iter_mut().for_each(|s| clean(&mut s.refs, &s.name));
        p.journeys.iter_mut().for_each(|j| clean(&mut j.refs, &j.name));

        // Links are checked at commit so parents and children can arrive in any order.
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        // A file that only moved carries its references along, whatever the scan says.
        for (from, to) in &crate::scan::diff(&old_manifest, manifest).renamed {
            tx.execute("UPDATE OR IGNORE source_refs SET path=?3 WHERE source_id=?1 AND path=?2", [source_id, from, to])?;
        }
        let mut touched = BTreeSet::new();
        for f in &p.features {
            tx.execute(
                "INSERT INTO features (id,parent_id,name,purpose,behaviour,audience,availability) VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id,name=excluded.name,purpose=excluded.purpose,
                   behaviour=excluded.behaviour,audience=excluded.audience,availability=excluded.availability",
                params![f.id, f.parent_id, f.name, f.purpose, f.behaviour, f.audience, f.availability],
            )?;
            write_refs(&tx, source_id, &f.id, &f.refs)?;
            touched.insert(f.id.clone());
        }
        for s in &p.screens {
            tx.execute(
                "INSERT INTO screens (id,parent_id,name,route,purpose,audience,reached_from) VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id,name=excluded.name,route=excluded.route,
                   purpose=excluded.purpose,audience=excluded.audience,reached_from=excluded.reached_from",
                params![s.id, s.parent_id, s.name, s.route, s.purpose, s.audience, s.reached_from],
            )?;
            tx.execute("DELETE FROM ui_elements WHERE screen_id=?1", [&s.id])?;
            for (i, e) in s.elements.iter().enumerate() {
                tx.execute(
                    "INSERT INTO ui_elements (screen_id,position,kind,label,detail,required) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![s.id, i as i64, e.kind, e.label, e.detail, e.required],
                )?;
            }
            tx.execute("DELETE FROM screen_features WHERE screen_id=?1", [&s.id])?;
            for f in &s.feature_ids {
                tx.execute("INSERT INTO screen_features (screen_id,feature_id) VALUES (?1,?2)", [&s.id, f])?;
            }
            write_refs(&tx, source_id, &s.id, &s.refs)?;
            touched.insert(s.id.clone());
        }
        for j in &p.journeys {
            tx.execute(
                "INSERT INTO journeys (id,name,actor,goal,trigger,success,recovery) VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name,actor=excluded.actor,goal=excluded.goal,
                   trigger=excluded.trigger,success=excluded.success,recovery=excluded.recovery",
                params![j.id, j.name, j.actor, j.goal, j.trigger, j.success, j.recovery],
            )?;
            tx.execute("DELETE FROM journey_steps WHERE journey_id=?1", [&j.id])?;
            for (i, step) in j.steps.iter().enumerate() {
                tx.execute(
                    "INSERT INTO journey_steps (journey_id,position,screen_id,action,result) VALUES (?1,?2,?3,?4,?5)",
                    params![j.id, i as i64, step.screen_id, step.action, step.result],
                )?;
            }
            write_refs(&tx, source_id, &j.id, &j.refs)?;
            touched.insert(j.id.clone());
        }

        // Retirement needs a reason in the files: something it rested on must have
        // changed here, and no other source may still implement it.
        for r in &p.retired {
            let Some((table, _)) = correctable(&r.id).filter(|_| ids.known.contains(&r.id)) else {
                return Err(Error::user(format!("The scan tried to retire an unknown record: {}.", r.id)));
            };
            let refs = rows(&tx, "SELECT source_id,path FROM source_refs WHERE record_id=?1", [&r.id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            let elsewhere = refs.iter().any(|(s, _)| s != source_id);
            let changed = refs.iter().any(|(s, path)| s == source_id && old_manifest.get(path) != manifest.get(path));
            if elsewhere || !changed || touched.contains(&r.id) {
                gaps.push(format!("Kept a record the scan wanted to retire, because the files do not support it: {}", r.reason));
                continue;
            }
            tx.execute(&format!("UPDATE {table} SET retired_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1"), [&r.id])?;
            log_decision(&tx, Decision { target: &r.id, authority: "scan", action: "retired", reason: &r.reason, ..Default::default() })?;
            touched.insert(r.id.clone());
        }

        for c in &p.conflicts {
            let hit = tx.execute(
                "UPDATE corrections SET conflict=?3 WHERE record_id=?1 AND field=?2 AND undone_at IS NULL",
                params![c.record_id, c.field, c.explanation],
            )?;
            if hit == 0 {
                gaps.push(format!("The scan reported a conflict with a correction that does not exist: {}", c.explanation));
            }
        }
        if let Some(overview) = p.overview.as_deref().filter(|o| !o.trim().is_empty()) {
            tx.execute("UPDATE product SET overview=?1", [overview])?;
        }

        // Only records whose meaning differs count as affected. A moved file changes
        // references, not what the product does.
        let after = observed(&tx)?;
        for name in after.features.iter().map(|f| (&f.name, &f.refs)).chain(after.screens.iter().map(|s| (&s.name, &s.refs))).filter_map(
            |(name, refs)| (!refs.is_empty() && refs.iter().all(|r| old_manifest.contains_key(&r.path) && !manifest.contains_key(&r.path))).then_some(name),
        ) {
            gaps.push(format!("{name}: its files are gone but it was not clearly removed. Check whether it still exists."));
        }
        let (before, after) = (before.without_refs(), after.without_refs());
        let affected: BTreeSet<String> = touched
            .into_iter()
            .filter(|id| {
                before.features.iter().find(|x| &x.id == id) != after.features.iter().find(|x| &x.id == id)
                    || before.screens.iter().find(|x| &x.id == id) != after.screens.iter().find(|x| &x.id == id)
                    || before.journeys.iter().find(|x| &x.id == id) != after.journeys.iter().find(|x| &x.id == id)
            })
            .collect();
        for id in &affected {
            if let Some((table, _)) = correctable(id).filter(|_| ids.known.contains(id)) {
                tx.execute(&format!("UPDATE {table} SET revision=revision+1 WHERE id=?1"), [id])?;
            }
        }

        // A baseline must exist for a change to be news; a first scan flags nothing.
        if !old_manifest.is_empty() {
            let mut reach = affected.clone();
            for knowledge in [&before, &after] {
                for s in knowledge.screens.iter().filter(|s| affected.contains(&s.id)) {
                    reach.extend(s.feature_ids.iter().cloned());
                }
            }
            let why = if p.changes.is_empty() { "The product changed since this was written.".to_string() } else { p.changes.join(" ") };
            flag_dependents(&tx, &reach, &why)?;
        }

        tx.execute("DELETE FROM source_files WHERE source_id=?1", [source_id])?;
        for (path, fingerprint) in manifest {
            tx.execute("INSERT INTO source_files (source_id,path,fingerprint) VALUES (?1,?2,?3)", [source_id, path, fingerprint])?;
        }
        tx.execute("UPDATE sources SET baseline_scan_id=?2 WHERE id=?1", [source_id, scan_id])?;
        tx.execute(
            "UPDATE scans SET status='complete', gaps=?2, changes=?3, finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
            params![scan_id, serde_json::to_string(&gaps)?, serde_json::to_string(&p.changes)?],
        )?;
        tx.commit()?;
        Ok(affected.into_iter().collect())
    }

    /// The founder overrides an interpretation. The observation underneath is kept.
    pub fn correct(&self, product_id: &str, record_id: &str, field: &str, value: &str, reason: &str) -> Result<Correction> {
        let (table, fields) = correctable(record_id).ok_or_else(|| Error::user("That record cannot be corrected."))?;
        // `field` is interpolated below, so it must come from the fixed list.
        let field = *fields.iter().find(|f| **f == field).ok_or_else(|| {
            Error::user(format!("Only {} can be corrected here. Observed behaviour changes when the product does.", fields.join(", ")))
        })?;
        if value.trim().is_empty() {
            return Err(Error::user("A correction cannot be empty."));
        }
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let observed: String = tx
            .query_row(&format!("SELECT {field} FROM {table} WHERE id=?1"), [record_id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Error::user("That record no longer exists."))?;
        let (replaces, previous): (Option<String>, Option<String>) = tx
            .query_row("SELECT id,value FROM corrections WHERE record_id=?1 AND field=?2 AND undone_at IS NULL", [record_id, field], |r| {
                Ok((Some(r.get(0)?), Some(r.get(1)?)))
            })
            .optional()?
            .unwrap_or_default();
        tx.execute(
            "UPDATE corrections SET undone_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE record_id=?1 AND field=?2 AND undone_at IS NULL",
            [record_id, field],
        )?;
        let correction = Correction {
            id: new_id("cor"),
            record_id: record_id.into(),
            field: field.into(),
            value: value.trim().into(),
            observed: observed.clone(),
            reason: reason.into(),
            conflict: None,
        };
        tx.execute(
            "INSERT INTO corrections (id,record_id,field,value,observed,reason,replaces,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![correction.id, record_id, field, correction.value, observed, reason, replaces],
        )?;
        log_decision(&tx, Decision {
            target: record_id,
            authority: "founder",
            action: "corrected",
            before: Some(previous.unwrap_or(observed)),
            after: Some(correction.value.clone()),
            reason,
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(correction)
    }

    pub fn undo_correction(&self, product_id: &str, correction_id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        let (record, field, value): (String, String, String) = tx
            .query_row("SELECT record_id,field,value FROM corrections WHERE id=?1 AND undone_at IS NULL", [correction_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| Error::user("That correction was already undone or replaced."))?;
        tx.execute("UPDATE corrections SET undone_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1", [correction_id])?;
        // Undo is one step back: a correction this one replaced becomes current again.
        tx.execute(
            "UPDATE corrections SET undone_at=NULL WHERE id=(SELECT replaces FROM corrections WHERE id=?1)",
            [correction_id],
        )?;
        log_decision(&tx, Decision {
            target: &record,
            authority: "founder",
            action: "correction undone",
            before: Some(value),
            after: Some(field),
            ..Default::default()
        })?;
        tx.commit()?;
        Ok(())
    }
}

/// Marks drafted plans that rest on changed records for another look. Ideas need no
/// mark: the PM judges them again. Never marks anything built, because a code
/// change is not proof that it shipped.
fn flag_dependents(tx: &Transaction<'_>, records: &BTreeSet<String>, why: &str) -> Result<()> {
    for id in records {
        tx.execute(
            "UPDATE roadmap_items SET needs_review=?2 WHERE built_at IS NULL AND plan_status='ready'
               AND idea_id IN (SELECT idea_id FROM idea_records WHERE record_id=?1)",
            [id.as_str(), why],
        )?;
    }
    Ok(())
}
