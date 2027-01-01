//! Where a source's files come from. `Repos::read` is the only way to turn a
//! source into files: nothing else may treat `Source::path` as a folder, because
//! for a source known only on GitHub it is not one.
//!
//! GitHub is read through a bare cache that belongs to the app, using the login
//! the GitHub CLI already has. The founder's checkout is only read from here: no
//! fetch, pull or configuration change happens in it.

use crate::error::{Error, Result};
use crate::process;
use crate::scan::{self, Survey, is_git};
use crate::store::Source;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const GITHUB: &str = "https://github.com";
/// How old the GitHub copy may be when it is the one being read, and when it is
/// only being compared with.
const READ_AGE: Duration = Duration::from_secs(60);
const COMPARE_AGE: Duration = Duration::from_secs(600);
const FETCH_LIMIT: Duration = Duration::from_secs(300);
/// How many commits are looked at for finished work, unless more are new.
const HISTORY: usize = 100;
const MAX_HISTORY: usize = 300;

pub struct Repos {
    root: PathBuf,
    host: String,
    /// Two fetches into one cache would fight over its locks.
    turn: tokio::sync::Mutex<()>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tip {
    pub branch: Option<String>,
    pub commit: String,
}

/// One commit on the branch that counts.
#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub id: String,
    /// Seconds since 1970.
    #[serde(skip)]
    pub at: i64,
    /// Not there the last time somebody looked.
    pub new: bool,
    pub message: String,
    pub files: Vec<String>,
}

/// How the two copies of a source stand against each other.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub repo: Option<String>,
    pub local: Option<Tip>,
    pub github: Option<Tip>,
    pub branches: Vec<String>,
    /// Commits only on this computer, and only on GitHub.
    pub ahead: usize,
    pub behind: usize,
    /// Files those commits touch.
    pub outgoing: Vec<String>,
    pub incoming: Vec<String>,
    pub uncommitted: Vec<String>,
    /// The copies share no history, so counting commits would mean nothing.
    pub unrelated: bool,
    /// When GitHub last answered, in milliseconds since 1970.
    pub checked_at: Option<u64>,
    pub problem: Option<String>,
}

/// "owner/name" from anything people paste or git stores: a remote URL, a page
/// address or the short form.
pub fn parse_repo(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = match text.to_lowercase().find("github.com") {
        Some(at) if at == 0 || text[..at].ends_with(['/', '@']) => text[at + "github.com".len()..].strip_prefix([':', '/'])?,
        Some(_) => return None,
        None if text.contains([':', '@']) => return None,
        None => text,
    };
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    let plain = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (plain(owner) && plain(name)).then(|| format!("{owner}/{name}"))
}

/// The GitHub repository a checkout belongs to. `origin` wins over other remotes.
pub async fn detect(folder: &Path) -> Option<String> {
    if !is_git(folder) {
        return None;
    }
    let remotes = scan::git(folder, &["config", "--get-regexp", r"^remote\..*\.url$"]).await?;
    let mut found: Vec<(bool, String)> = remotes
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(key, url)| Some((key != "remote.origin.url", parse_repo(url)?)))
        .collect();
    found.sort_by_key(|(other, _)| *other);
    found.into_iter().next().map(|(_, repo)| repo)
}

/// The path that stands in for a folder until one is added.
pub fn placeholder(repo: &str) -> String {
    format!("github.com/{repo}")
}

/// Finished work is only found on GitHub, so a product needs one source that is there.
/// Others can be plain folders.
pub fn on_github(sources: &[Source]) -> Result<()> {
    if sources.iter().any(|s| s.repo.is_some()) {
        return Ok(());
    }
    Err(Error::user("This product is not connected to GitHub yet, and that is where I see what is finished. Connect it in Sources."))
}

/// The folder on this computer, for a source that has one.
pub fn folder(source: &Source) -> Option<&Path> {
    let only_github = source.repo.as_ref().is_some_and(|repo| source.path == placeholder(repo));
    (!only_github).then(|| Path::new(&source.path))
}

impl Repos {
    pub fn new(root: PathBuf, host: impl Into<String>) -> Self {
        Repos { root, host: host.into(), turn: tokio::sync::Mutex::new(()) }
    }

    /// Reads the one copy the founder chose. The two are never blended.
    pub async fn read(&self, source: &Source, stage: Option<&Path>) -> Result<Survey> {
        if source.reads != "github" {
            let folder = folder(source).ok_or_else(|| Error::user("This source has no folder on this computer yet."))?;
            return scan::survey(folder, &source.skip, stage).await;
        }
        let repo = source.repo.as_deref().ok_or_else(|| Error::user("This source is not linked to GitHub."))?;
        let stale = self.refresh(repo, READ_AGE).await.err();
        let _turn = self.turn.lock().await;
        let cache = self.cache(repo);
        let tip = match (self.tip(&cache, source).await, &stale) {
            (Some(tip), _) => tip,
            (None, Some(e)) => return Err(Error::user(e.to_string())),
            (None, None) => return Err(Error::user(format!("{repo} has no branch called {}.", source.git_ref.as_deref().unwrap_or("that")))),
        };
        let staging = self.root.join("staging");
        std::fs::create_dir_all(&staging)?;
        let copy = tempfile::tempdir_in(staging)?;
        let tree = copy.path().join("tree");
        std::fs::create_dir_all(&tree)?;
        let index = copy.path().join("index");
        for args in [&["read-tree", tip.commit.as_str()][..], &["checkout-index", "-a", "-f"]] {
            let mut command = self.git(&cache);
            command.env("GIT_INDEX_FILE", &index).arg("--work-tree").arg(&tree);
            // Bytes as committed, with no filter program run on them.
            command.args(["-c", "core.autocrlf=false", "-c", "core.symlinks=false"]);
            command.args(["-c", "filter.lfs.smudge=", "-c", "filter.lfs.process=", "-c", "filter.lfs.required=false"]);
            run(command.args(args)).await.map_err(|e| Error::user(format!("The GitHub copy could not be unpacked: {e}")))?;
        }
        let mut survey = scan::survey(&tree, &source.skip, stage).await?;
        survey.commit = Some(tip.commit);
        survey.branch = tip.branch;
        if let Some(e) = stale {
            survey.gaps.push(format!("{e} An earlier copy was read, so newer changes may be missing."));
        }
        Ok(survey)
    }

    /// Compares the two copies. `now` asks GitHub even if it answered recently.
    pub async fn compare(&self, source: &Source, now: bool) -> Link {
        let mut link = Link { repo: source.repo.clone(), ..Link::default() };
        let local = folder(source).filter(|f| is_git(f));
        if let Some(folder) = local {
            if let Some(commit) = scan::git(folder, &["rev-parse", "--verify", "HEAD"]).await {
                let branch = scan::git(folder, &["branch", "--show-current"]).await.filter(|b| !b.is_empty());
                link.local = Some(Tip { branch, commit });
            }
            let status = scan::git(folder, &["status", "--porcelain", "-z", "--no-renames", "--untracked-files=all"]).await.unwrap_or_default();
            // git() trims, which can eat the first line's leading status space.
            link.uncommitted = names(&status).iter().filter_map(|l| l.trim_start().split_once(' ')).map(|(_, path)| path.trim_start().to_string()).collect();
        }
        let Some(repo) = source.repo.as_deref() else { return link };
        if let Err(e) = self.refresh(repo, if now { Duration::ZERO } else { COMPARE_AGE }).await {
            link.problem = Some(e.to_string());
        }
        let _turn = self.turn.lock().await;
        let cache = self.cache(repo);
        link.checked_at = self.checked(&cache).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
        link.github = self.tip(&cache, source).await;
        let listed = run(self.git(&cache).args(["for-each-ref", "--format=%(refname:lstrip=3)", "refs/remotes/origin"])).await.unwrap_or_default();
        link.branches = listed.lines().filter(|b| *b != "HEAD").map(String::from).collect();
        let (Some(folder), Some(here), Some(there)) = (local, &link.local, &link.github) else { return link };
        if here.commit == there.commit {
            return link;
        }
        // Brings the checkout's own commits into the cache, unpushed ones included.
        let reference = format!("refs/local/{}", source.id);
        let brought = run(self.git(&cache).args(["fetch", "--quiet", "--no-tags", "--no-write-fetch-head"]).arg(folder).arg(format!("+HEAD:{reference}"))).await;
        if let Err(e) = brought {
            link.problem.get_or_insert(format!("The two copies could not be compared: {e}"));
            return link;
        }
        let (here, there) = (here.commit.clone(), there.commit.clone());
        if run(self.git(&cache).args(["merge-base", &here, &there])).await.is_err() {
            link.unrelated = true;
            return link;
        }
        let counts = run(self.git(&cache).args(["rev-list", "--left-right", "--count", &format!("{here}...{there}")])).await.unwrap_or_default();
        let mut counts = counts.split_whitespace().filter_map(|n| n.parse().ok());
        (link.ahead, link.behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
        for (from, to, files) in [(&there, &here, &mut link.outgoing), (&here, &there, &mut link.incoming)] {
            let changed = run(self.git(&cache).args(["diff", "--name-only", "--no-renames", "-z", &format!("{from}...{to}")])).await;
            *files = names(&changed.unwrap_or_default());
        }
        link
    }

    /// The newest commit on GitHub and the recent ones up to it, newest first. All of
    /// them are new if `since` is no longer in the history. An old copy will not do:
    /// unless GitHub answers, this fails.
    pub async fn history(&self, source: &Source, since: Option<&str>) -> Result<(String, Vec<Commit>)> {
        let repo = source.repo.as_deref().ok_or_else(|| Error::user("This source is not linked to GitHub."))?;
        self.refresh(repo, READ_AGE).await?;
        let _turn = self.turn.lock().await;
        let cache = self.cache(repo);
        let tip = self.tip(&cache, source).await.ok_or_else(|| Error::user(format!("{repo} has no branch called {}.", source.git_ref.as_deref().unwrap_or("that"))))?.commit;
        let failed = |e| Error::user(format!("The history of {repo} could not be read: {e}"));
        let mut fresh = None;
        if let Some(since) = since
            && run(self.git(&cache).args(["merge-base", "--is-ancestor", since, &tip])).await.is_ok()
        {
            let listed = run(self.git(&cache).args(["rev-list", &format!("{since}..{tip}")])).await.map_err(failed)?;
            fresh = Some(listed.lines().map(String::from).collect::<Vec<_>>());
        }
        // Some older ones as well: an idea is often finished in several pushes.
        let count = fresh.as_ref().map_or(0, Vec::len).clamp(HISTORY, MAX_HISTORY).to_string();
        let log = run(self.git(&cache).args(["log", "--format=%x1e%H%x1f%ct%x1f%B%x1f", "--name-only", "-n", &count, &tip])).await.map_err(failed)?;
        let commits = log.split('\u{1e}').filter_map(|entry| {
            let mut parts = entry.split('\u{1f}');
            let id = parts.next()?.trim().to_string();
            let at = parts.next()?.parse().ok()?;
            let message = parts.next()?.trim().chars().take(1000).collect();
            let files = parts.next()?.lines().filter(|l| !l.is_empty()).take(25).map(String::from).collect();
            Some(Commit { new: fresh.as_ref().is_none_or(|f| f.contains(&id)), id, at, message, files })
        });
        Ok((tip, commits.collect()))
    }

    fn cache(&self, repo: &str) -> PathBuf {
        self.root.join("repos").join(format!("{}.git", repo.to_lowercase().replace('/', "~")))
    }

    fn checked(&self, cache: &Path) -> Option<SystemTime> {
        std::fs::metadata(cache.join("checked")).and_then(|m| m.modified()).ok()
    }

    fn git(&self, cache: &Path) -> tokio::process::Command {
        let mut command = quiet_git();
        command.args(["-c", "core.hooksPath=", "--git-dir"]).arg(cache);
        command
    }

    async fn tip(&self, cache: &Path, source: &Source) -> Option<Tip> {
        let branch = match &source.git_ref {
            Some(branch) => branch.clone(),
            None => run(self.git(cache).args(["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])).await.ok()?.strip_prefix("origin/")?.to_string(),
        };
        let commit = run(self.git(cache).args(["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{branch}^{{commit}}")])).await.ok()?;
        Some(Tip { branch: Some(branch), commit })
    }

    /// Brings the cache up to date unless GitHub answered within `age`.
    async fn refresh(&self, repo: &str, age: Duration) -> Result<()> {
        let _turn = self.turn.lock().await;
        let cache = self.cache(repo);
        if self.checked(&cache).and_then(|t| t.elapsed().ok()).is_some_and(|elapsed| elapsed < age) {
            return Ok(());
        }
        let url = format!("{}/{repo}.git", self.host);
        let work = async {
            if !cache.join("HEAD").exists() {
                std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
                run(self.git(&cache).args(["init", "--quiet", "--bare"])).await?;
            }
            let head = run(self.git(&cache).args(LOGIN).args(["ls-remote", "--symref", &url, "HEAD"])).await?;
            let fetch = ["fetch", "--quiet", "--prune", "--no-tags", &url, "+refs/heads/*:refs/remotes/origin/*"];
            run(self.git(&cache).args(LOGIN).args(fetch)).await?;
            if let Some(branch) = head.lines().find_map(|l| l.strip_prefix("ref: refs/heads/")?.split_whitespace().next()) {
                run(self.git(&cache).args(["symbolic-ref", "refs/remotes/origin/HEAD", &format!("refs/remotes/origin/{branch}")])).await?;
            }
            std::fs::write(cache.join("checked"), "").map_err(|e| e.to_string())
        };
        match tokio::time::timeout(FETCH_LIMIT, work).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) if is_refusal(&e) => Err(not_shown(repo)),
            Ok(Err(e)) => Err(Error::user(format!("GitHub could not be reached for {repo}: {}", e.lines().last().unwrap_or("no reason given")))),
            Err(_) => Err(Error::user(format!("GitHub took too long to send {repo}."))),
        }
    }

    /// The reason not to add this repository, if GitHub clearly says no. Being
    /// offline or slow is not an answer, so it is not a reason.
    pub async fn missing(&self, repo: &str) -> Option<Error> {
        let mut ask = quiet_git();
        ask.args(LOGIN).args(["ls-remote", &format!("{}/{repo}.git", self.host), "HEAD"]).kill_on_drop(true);
        match tokio::time::timeout(Duration::from_secs(10), run(&mut ask)).await {
            Ok(Err(e)) if is_refusal(&e) => Some(not_shown(repo)),
            _ => None,
        }
    }
}

/// Git that never stops to ask for a password.
fn quiet_git() -> tokio::process::Command {
    let mut command = process::command("git");
    command.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never");
    command
}

/// Only for one call: the GitHub CLI's login, and nothing written to git's settings.
const LOGIN: [&str; 4] = ["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"];

/// GitHub answered, and the answer was no. It says the same for a wrong name and for
/// a private repository this login cannot see.
fn is_refusal(e: &str) -> bool {
    ["not found", "Username", "Authentication", "does not appear to be a git repository"].iter().any(|no| e.contains(no))
}

fn not_shown(repo: &str) -> Error {
    Error::user(format!(
        "GitHub does not show {repo} to this computer. Check the name, and that the GitHub CLI is signed in to an account that can see it (gh auth login)."
    ))
}

/// What the GitHub CLI's login can see.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// None when it is signed in, otherwise what to do about it.
    pub problem: Option<String>,
    pub repos: Vec<String>,
}

pub async fn account() -> Account {
    let found = process::command("gh")
        .env("GH_PROMPT_DISABLED", "1")
        .args(["api", "user/repos?per_page=100&sort=pushed", "--jq", ".[].full_name"])
        .output()
        .await;
    let problem = match &found {
        Err(_) => Some("The GitHub CLI is not installed. Public repositories still work if you type their name."),
        Ok(out) if !out.status.success() => Some("The GitHub CLI is not signed in, or GitHub cannot be reached. Run \"gh auth login\" in a terminal, then try again."),
        Ok(_) => None,
    };
    let repos = found.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect());
    Account { problem: problem.map(String::from), repos: repos.unwrap_or_default() }
}

fn names(output: &str) -> Vec<String> {
    output.split('\0').filter(|n| !n.is_empty()).map(String::from).collect()
}

async fn run(command: &mut tokio::process::Command) -> std::result::Result<String, String> {
    let output = command.output().await.map_err(|_| "Git is not installed.".to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
