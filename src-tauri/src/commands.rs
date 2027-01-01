//! Thin Tauri surface. Every call names its product, so an answer can only ever
//! land where the question was asked.

use crate::agent::{ClaudeCli, Connection};
use crate::error::{Error, Result};
use crate::inbox::{self, Progress, Sending};
use crate::pm::{Pm, ScanOutcome, Target};
use crate::prompts::{self, Prompt};
use crate::repos::{self, Repos};
use crate::scan;
use crate::store::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::State;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

pub struct App {
    pub store: Arc<Store>,
    pub claude: ClaudeCli,
    pub repos: Repos,
    pub jobs: Mutex<HashMap<String, CancellationToken>>,
}

type S<'a> = State<'a, App>;

/// Registers a running job for cancellation and always unregisters it.
struct Running<'a>(&'a App, String);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.jobs.lock().unwrap().remove(&self.1);
    }
}

impl App {
    /// None if this job is running already.
    fn start_once(&self, job: String, progress: Channel<String>) -> Option<(Pm<'_>, Running<'_>)> {
        let cancel = CancellationToken::new();
        let mut jobs = self.jobs.lock().unwrap();
        if jobs.contains_key(&job) {
            return None;
        }
        jobs.insert(job.clone(), cancel.clone());
        drop(jobs);
        Some(self.working(job, progress, cancel))
    }

    fn start(&self, job: String, progress: Channel<String>) -> (Pm<'_>, Running<'_>) {
        let cancel = CancellationToken::new();
        self.jobs.lock().unwrap().insert(job.clone(), cancel.clone());
        self.working(job, progress, cancel)
    }

    fn working(&self, job: String, progress: Channel<String>, cancel: CancellationToken) -> (Pm<'_>, Running<'_>) {
        let progress = Arc::new(move |step| {
            let _ = progress.send(step);
        });
        (Pm { store: &self.store, agent: &self.claude, repos: &self.repos, progress, cancel }, Running(self, job))
    }
}

#[tauri::command]
pub fn cancel_job(app: S, job: String) {
    if let Some(token) = app.jobs.lock().unwrap().get(&job) {
        token.cancel();
    }
}

#[tauri::command]
pub fn list_products(app: S) -> Result<Vec<ProductSummary>> {
    app.store.products()
}

#[tauri::command]
pub fn create_product(app: S, name: String, description: String) -> Result<ProductSummary> {
    app.store.create_product(&name, &description)
}

#[tauri::command]
pub fn get_strategy(app: S, product: String) -> Result<Strategy> {
    app.store.strategy(&product)
}

#[tauri::command]
pub fn decide_priority(app: S, product: String, id: String, revision: i64, approve: bool, edited: Option<PriorityDraft>) -> Result<()> {
    app.store.decide_priority(&product, &id, revision, approve, edited.as_ref())
}

#[tauri::command]
pub fn add_priority(app: S, product: String, draft: PriorityDraft) -> Result<String> {
    app.store.add_priority(&product, &draft)
}

#[tauri::command]
pub async fn propose_strategy(app: S<'_>, product: String, job: String, progress: Channel<String>) -> Result<()> {
    let (pm, _running) = app.start(job, progress);
    pm.propose_strategy(&product).await
}

#[tauri::command]
pub fn list_sources(app: S, product: String) -> Result<Vec<Source>> {
    app.store.sources(&product)
}

/// What a scan would read and withhold, shown before anything is sent to Claude.
#[tauri::command]
pub async fn preview_source(app: S<'_>, product: String, source: String) -> Result<scan::Survey> {
    app.repos.read(&app.store.source(&product, &source)?, None).await
}

/// Adds a folder, joined to its GitHub repository if it has one. Until the product has
/// a repository, only a folder that is in one will do. The first one is
/// where the coding agent gets its inbox. Returns that folder if its CLAUDE.md changed.
#[tauri::command]
pub async fn add_source(app: S<'_>, product: String, path: String) -> Result<Option<String>> {
    let folder = Path::new(&path);
    let kind = if scan::is_git(folder) { "git" } else { "folder" };
    let repo = repos::detect(folder).await;
    if repo.is_none() && repos::on_github(&app.store.sources(&product)?).is_err() {
        return Err(Error::user(
            "That folder is not on GitHub yet, and that is where I see what is finished. Ask Claude Code to \"put this project in a private GitHub repository\", then add the folder again. If it is there already, use Connect GitHub first.",
        ));
    }
    let id = app.store.add_source(&product, kind, &path, repo.as_deref())?;
    // With several and none chosen, which one it is stays the founder's call.
    if app.store.sources(&product)?.iter().filter(|s| repos::folder(s).is_some()).count() > 1 {
        return Ok(None);
    }
    inbox::use_as_main(&app.store, &product, &id).map_err(|e| Error::user(format!("The folder was added, but your coding agent's inbox was not. {e}")))
}

/// Moves the coding agent's inbox to this folder, for whatever is sent from now on.
/// Returns the folder if its CLAUDE.md changed.
#[tauri::command(async)]
pub fn set_main_source(app: S, product: String, id: String) -> Result<Option<String>> {
    inbox::use_as_main(&app.store, &product, &id)
}

/// Leaves items for the coding agent, together. Returns the folder if its CLAUDE.md
/// changed, which a session that is already open will not have read.
#[tauri::command(async)]
pub fn send_to_inbox(app: S, product: String, items: Vec<Sending>) -> Result<Option<String>> {
    inbox::send(&app.store, &product, &items)
}

/// What was sent to the coding agent and where it is now, by item.
#[tauri::command(async)]
pub fn list_inbox(app: S, product: String) -> Result<HashMap<String, Progress>> {
    inbox::progress(&app.store, &product)
}

#[tauri::command]
pub async fn add_github_source(app: S<'_>, product: String, repo: String) -> Result<String> {
    let repo = repos::parse_repo(&repo).ok_or_else(|| Error::user("Enter a GitHub repository as owner/name, or paste its address."))?;
    if let Some(no) = app.repos.missing(&repo).await {
        return Err(no);
    }
    app.store.add_github_source(&product, &repo)
}

/// Whether the GitHub CLI is signed in, and the repositories it can see.
#[tauri::command]
pub async fn github_account() -> repos::Account {
    repos::account().await
}

/// How a source's two copies compare. `now` asks GitHub even if it answered recently.
#[tauri::command]
pub async fn compare_source(app: S<'_>, product: String, source: String, now: bool) -> Result<repos::Link> {
    let mut found = app.store.source(&product, &source)?;
    // A checkout may have been added before it had a remote.
    if let (None, Some(repo)) = (&found.repo, repos::detect(Path::new(&found.path)).await) {
        app.store.link_source(&product, &source, &repo)?;
        found = app.store.source(&product, &source)?;
    }
    Ok(app.repos.compare(&found, now).await)
}

#[tauri::command]
pub fn set_source(app: S, product: String, id: String, reads: String, git_ref: Option<String>, skip: Vec<String>) -> Result<()> {
    app.store.set_source(&product, &id, &reads, git_ref.as_deref(), &skip)
}

#[tauri::command]
pub async fn scan_source(app: S<'_>, product: String, source: String, job: String, progress: Channel<String>) -> Result<ScanOutcome> {
    repos::on_github(&app.store.sources(&product)?)?;
    let (pm, _running) = app.start(job, progress);
    pm.scan(&product, &source).await
}

#[tauri::command]
pub fn get_knowledge(app: S, product: String) -> Result<Knowledge> {
    app.store.knowledge(&product)
}

#[tauri::command]
pub fn correct_record(app: S, product: String, record: String, field: String, value: String) -> Result<Correction> {
    app.store.correct(&product, &record, &field, &value, "Edited directly")
}

#[tauri::command]
pub fn undo_correction(app: S, product: String, id: String) -> Result<()> {
    app.store.undo_correction(&product, &id)
}

#[tauri::command]
pub fn list_ideas(app: S, product: String) -> Result<Vec<Idea>> {
    app.store.ideas(&product)
}

#[tauri::command]
pub fn add_idea(app: S, product: String, original: String) -> Result<String> {
    app.store.add_idea(&product, &original)
}

#[tauri::command]
pub fn move_idea(app: S, product: String, id: String, before: Option<String>) -> Result<()> {
    app.store.move_idea(&product, &id, before.as_deref())
}

#[tauri::command]
pub fn like_idea(app: S, product: String, id: String, liked: bool) -> Result<()> {
    app.store.like_idea(&product, &id, liked)
}

#[tauri::command]
pub fn set_idea_open(app: S, product: String, id: String, open: bool) -> Result<()> {
    app.store.set_idea_open(&product, &id, open)
}

#[tauri::command(async)]
pub fn merge_idea(app: S, product: String, id: String, into: String) -> Result<()> {
    inbox::merge(&app.store, &product, &id, &into)
}

#[tauri::command]
pub fn split_idea(app: S, product: String, id: String) -> Result<()> {
    app.store.split_idea(&product, &id)
}

/// The PM judges the ideas, adds its own and lays out the plan.
#[tauri::command]
pub async fn review_product(app: S<'_>, product: String, because: String, job: String, progress: Channel<String>) -> Result<()> {
    repos::on_github(&app.store.sources(&product)?)?;
    let (pm, _running) = app.start(job, progress);
    pm.review(&product, &because).await
}

#[tauri::command]
pub fn get_board(app: S, product: String) -> Result<Board> {
    app.store.board(&product)
}

#[tauri::command]
pub fn list_roadmap(app: S, product: String) -> Result<Vec<RoadmapItem>> {
    app.store.roadmap(&product)
}

#[tauri::command]
pub fn place(app: S, product: String, id: String, milestone: Option<i64>, before: Option<String>) -> Result<String> {
    app.store.place(&product, &id, milestone, before.as_deref())
}

#[tauri::command]
pub fn unpin(app: S, product: String, id: String) -> Result<()> {
    app.store.unpin(&product, &id)
}

/// Looks on GitHub for finished work and takes it off the list. One at a time for each
/// product, whatever asks for it: a second one does nothing.
#[tauri::command]
pub async fn check_done(app: S<'_>, product: String, progress: Channel<String>) -> Result<Vec<String>> {
    let Some((pm, _running)) = app.start_once(format!("check:{product}"), progress) else { return Ok(vec![]) };
    pm.check_done(&product).await
}

#[tauri::command]
pub fn seen_done(app: S, product: String) -> Result<()> {
    app.store.seen_done(&product)
}

#[tauri::command]
pub fn set_built(app: S, product: String, id: String, built: bool) -> Result<()> {
    app.store.set_built(&product, &id, built)
}

#[tauri::command]
pub async fn plan_roadmap_item(app: S<'_>, product: String, id: String, job: String, progress: Channel<String>) -> Result<()> {
    let (pm, _running) = app.start(job, progress);
    pm.plan(&product, &id).await
}

#[tauri::command]
pub fn edit_prompt(app: S, product: String, id: String, revision: i64, prompt: String) -> Result<()> {
    app.store.edit_prompt(&product, &id, revision, &prompt)
}

#[tauri::command]
pub fn mark_copied(app: S, product: String, handoff: String, prompt: String) -> Result<()> {
    app.store.mark_copied(&product, &handoff, &prompt)
}

#[tauri::command]
pub fn clear_review(app: S, product: String, id: String) -> Result<()> {
    app.store.clear_review(&product, &id)
}

#[tauri::command]
pub fn list_messages(app: S, product: String, target: String) -> Result<Vec<Message>> {
    app.store.messages(&product, &target)
}

#[tauri::command]
pub async fn send_message(
    app: S<'_>,
    product: String,
    target: Target,
    message: String,
    job: String,
    progress: Channel<String>,
) -> Result<bool> {
    let (pm, _running) = app.start(job, progress);
    pm.chat(&product, &target, &message).await
}

#[tauri::command]
pub async fn claude_status(app: S<'_>) -> Result<Connection> {
    Ok(app.claude.connection().await)
}

#[tauri::command]
pub fn get_claude_path(app: S) -> Result<Option<String>> {
    app.store.preference("claude_path")
}

#[tauri::command]
pub fn set_claude_path(app: S, path: Option<String>) -> Result<()> {
    app.store.set_preference("claude_path", path.as_deref().map(str::trim).filter(|p| !p.is_empty()))
}

#[tauri::command]
pub fn list_prompts(app: S) -> Result<Vec<Prompt>> {
    prompts::all(app.store.root())
}

#[tauri::command]
pub fn set_prompt(app: S, name: String, text: Option<String>) -> Result<()> {
    prompts::set(app.store.root(), &name, text.as_deref())
}
