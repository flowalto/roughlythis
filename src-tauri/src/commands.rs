//! Thin Tauri surface. Every call names its product, so an answer can only ever
//! land where the question was asked.

use crate::agent::{ClaudeCli, Connection};
use crate::error::{Error, Result};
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
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

pub struct App {
    pub store: Arc<Store>,
    pub claude: ClaudeCli,
    pub repos: Repos,
    pub jobs: Mutex<HashMap<String, CancellationToken>>,
    /// Ideas can be dropped in by the dozen, and each investigation is a process of
    /// its own. Only these queue: chat, scans and plans never wait behind them.
    pub investigations: Semaphore,
}

pub const MAX_INVESTIGATIONS: usize = 3;

type S<'a> = State<'a, App>;

/// Registers a running job for cancellation and always unregisters it.
struct Running<'a>(&'a App, String);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.jobs.lock().unwrap().remove(&self.1);
    }
}

impl App {
    fn start(&self, job: String, progress: Channel<String>) -> (Pm<'_>, Running<'_>) {
        let cancel = CancellationToken::new();
        self.jobs.lock().unwrap().insert(job.clone(), cancel.clone());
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

/// Adds a folder, joined to its GitHub repository if it has one.
#[tauri::command]
pub async fn add_source(app: S<'_>, product: String, path: String) -> Result<String> {
    let folder = Path::new(&path);
    let kind = if scan::is_git(folder) { "git" } else { "folder" };
    app.store.add_source(&product, kind, &path, repos::detect(folder).await.as_deref())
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
    app.store.add_idea(&product, &original, "founder")
}

#[tauri::command]
pub async fn investigate_idea(
    app: S<'_>,
    product: String,
    id: String,
    because: Option<String>,
    job: String,
    progress: Channel<String>,
) -> Result<()> {
    let (pm, _running) = app.start(job, progress);
    if app.investigations.available_permits() == 0 {
        (pm.progress)("Waiting for other investigations to finish".into());
    }
    // Queued before the idea is marked as under way and before its time limit starts.
    let _turn = tokio::select! {
        turn = app.investigations.acquire() => turn.expect("the semaphore is never closed"),
        _ = pm.cancel.cancelled() => return Err(Error::Cancelled),
    };
    pm.investigate(&product, &id, because.as_deref().unwrap_or_default()).await
}

#[tauri::command]
pub fn list_investigations(app: S, product: String, idea: String) -> Result<Vec<PastInvestigation>> {
    app.store.investigations(&product, &idea)
}

#[tauri::command]
pub fn override_recommendation(app: S, product: String, id: String, call: Option<String>, reason: String) -> Result<()> {
    app.store.override_recommendation(&product, &id, call.as_deref(), &reason)
}

#[tauri::command]
pub fn reopen_recommendation(app: S, product: String, id: String) -> Result<()> {
    app.store.reopen_recommendation(&product, &id)
}

#[tauri::command]
pub fn choose_option(app: S, product: String, idea: String, title: String, reason: String) -> Result<String> {
    app.store.choose_option(&product, &idea, &title, &reason)
}

#[tauri::command]
pub fn set_idea_problem(app: S, product: String, id: String, revision: i64, problem: String) -> Result<String> {
    app.store.set_idea_problem(&product, &id, revision, &problem, "Edited directly")
}

#[tauri::command]
pub fn move_idea(app: S, product: String, id: String, status: String, index: usize) -> Result<()> {
    app.store.move_idea(&product, &id, &status, index)
}

#[tauri::command]
pub fn reject_recommendation(app: S, product: String, id: String, reason: String) -> Result<()> {
    app.store.reject_recommendation(&product, &id, &reason)
}

#[tauri::command]
pub fn add_to_roadmap(app: S, product: String, recommendation: String) -> Result<String> {
    app.store.add_to_roadmap(&product, &recommendation)
}

#[tauri::command]
pub fn list_roadmap(app: S, product: String) -> Result<Vec<RoadmapItem>> {
    app.store.roadmap(&product)
}

#[tauri::command]
pub fn move_roadmap_item(app: S, product: String, id: String, lane: String, index: usize) -> Result<()> {
    app.store.move_roadmap_item(&product, &id, &lane, index)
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
pub fn clear_review(app: S, product: String, record: String) -> Result<()> {
    app.store.clear_review(&product, &record)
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
