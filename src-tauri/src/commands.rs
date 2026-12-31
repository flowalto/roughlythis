//! Thin Tauri surface. Every call names its product, so an answer can only ever
//! land where the question was asked.

use crate::agent::{ClaudeCli, Connection};
use crate::error::{Error, Result};
use crate::inbox::{self, Picture, Progress};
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
    fn start(&self, job: String, progress: Channel<String>) -> (Pm<'_>, Running<'_>) {
        let cancel = CancellationToken::new();
        self.jobs.lock().unwrap().insert(job.clone(), cancel.clone());
        let progress = Arc::new(move |step| {
            let _ = progress.send(step);
        });
        (Pm { store: &self.store, agent: &self.claude, repos: &self.repos, progress, cancel }, Running(self, job))
    }

    /// Makes a source's folder the one the coding agent gets its work in, and returns it
    /// if its CLAUDE.md changed. A folder that cannot be set up is not chosen.
    fn use_as_main(&self, product: &str, id: &str) -> Result<Option<String>> {
        let source = self.store.source(product, id)?;
        let folder = repos::folder(&source).ok_or_else(|| Error::user("This source has no folder on this computer yet."))?;
        let changed = inbox::set_up(folder)?;
        self.store.set_main_source(product, id)?;
        Ok(changed.then_some(source.path))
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

/// Adds a folder, joined to its GitHub repository if it has one. The first one is
/// where the coding agent gets its inbox. Returns that folder if its CLAUDE.md changed.
#[tauri::command]
pub async fn add_source(app: S<'_>, product: String, path: String) -> Result<Option<String>> {
    let folder = Path::new(&path);
    let kind = if scan::is_git(folder) { "git" } else { "folder" };
    let id = app.store.add_source(&product, kind, &path, repos::detect(folder).await.as_deref())?;
    // With several and none chosen, which one it is stays the founder's call.
    if app.store.sources(&product)?.iter().filter(|s| repos::folder(s).is_some()).count() > 1 {
        return Ok(None);
    }
    app.use_as_main(&product, &id).map_err(|e| Error::user(format!("The folder was added, but your coding agent's inbox was not. {e}")))
}

/// Moves the coding agent's inbox to this folder, for whatever is sent from now on.
/// Returns the folder if its CLAUDE.md changed.
#[tauri::command(async)]
pub fn set_main_source(app: S, product: String, id: String) -> Result<Option<String>> {
    app.use_as_main(&product, &id)
}

/// Leaves an item for the coding agent with everything it needs. Returns the folder if
/// its CLAUDE.md changed, which a session that is already open will not have read.
#[tauri::command(async)]
pub fn send_to_inbox(app: S, product: String, id: String, handoff: String, prompt: String, pictures: Vec<Picture>) -> Result<Option<String>> {
    let store = &app.store;
    if prompt.trim().is_empty() {
        return Err(Error::user("The prompt cannot be empty."));
    }
    let item = store.roadmap_item(&product, &id)?;
    if item.handoff.as_ref().is_none_or(|h| h.id != handoff) {
        return Err(Error::user("This plan changed while you were looking at it, so nothing was sent. Check it and send again."));
    }
    let sources = store.sources(&product)?;
    let folders: Vec<&Source> = sources.iter().filter(|s| repos::folder(s).is_some()).collect();
    let main = match (sources.iter().find(|s| s.main), folders.as_slice()) {
        (Some(main), _) => main,
        (None, [only]) => only,
        (None, []) => return Err(Error::user("Your coding agent has no folder to find this in. Add the one it works in, in Sources.")),
        (None, _) => return Err(Error::user("Choose the folder your coding agent works in first, in Sources.")),
    };
    let changed = app.use_as_main(&product, &main.id)?;
    let folder = Path::new(&main.path);

    let idea = item.idea_id.as_deref().map(|id| store.idea(&product, id)).transpose()?;
    let mut said = idea.as_ref().map(|i| store.said(&product, &i.id)).transpose()?.unwrap_or_default();
    said.extend(store.said(&product, &id)?);
    let strategy = store.strategy(&product)?;
    let sent = store.now(&product)?;
    // New every time: an earlier copy of this item may be anywhere in the inbox.
    let name = inbox::name(&item.title, &new_id("snt"));
    let files = inbox::files(&inbox::Work {
        item: &item,
        idea: idea.as_ref(),
        said: &said,
        product: &strategy,
        name: &name,
        prompt: &prompt,
        sent: &sent,
        pictures: &pictures,
    })?;
    let before = store.sent(&product)?.into_iter().find(|s| s.item == id);
    inbox::leave(folder, &name, &files)?;
    if let Err(e) = store.mark_sent(&product, &handoff, &prompt, &name, &sent) {
        inbox::withdraw(folder, &name);
        return Err(e);
    }
    // One that nobody took is replaced. One that was taken stays with whoever has it.
    // It may be in another folder, if the main one has changed since.
    if let Some(before) = before {
        folders.iter().for_each(|s| inbox::withdraw(Path::new(&s.path), &before.folder));
    }
    Ok(changed)
}

/// What was sent to the coding agent and where it is now, by item.
#[tauri::command(async)]
pub fn list_inbox(app: S, product: String) -> Result<HashMap<String, Progress>> {
    let sources = app.store.sources(&product)?;
    let found = app.store.sent(&product)?.into_iter().filter_map(|s| {
        // Not only the main folder: it may have changed since this was sent.
        let (state, result) = sources.iter().filter_map(repos::folder).find_map(|folder| inbox::find(folder, &s.folder))?;
        Some((s.item, Progress { state, result, sent_at: s.at, changed: s.changed }))
    });
    Ok(found.collect())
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

/// The PM judges the ideas, adds its own and lays out the plan.
#[tauri::command]
pub async fn review_product(app: S<'_>, product: String, because: String, job: String, progress: Channel<String>) -> Result<()> {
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
