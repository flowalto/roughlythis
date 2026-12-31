//! Local inventory. Rust decides which files exist, which may be read and what
//! changed. The agent only ever sees a staged copy of the permitted files, so
//! exclusions are enforced here and not left to a prompt.

use crate::error::{Error, Result};
use crate::inbox;
use crate::process;
use crate::store::Manifest;
use ignore::WalkBuilder;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 512 * 1024;
const MAX_FILES: usize = 6000;

/// Dependencies and generated output, skipped even when nothing ignores them.
const SKIP_DIRS: &[&str] =
    &["node_modules", "target", "dist", "build", "out", "vendor", "venv", "__pycache__", "coverage", "bin", "obj"];
const SKIP_FILES: &[&str] = &["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "cargo.lock", "poetry.lock", "uv.lock"];
const SECRET_EXTENSIONS: &[&str] =
    &["pem", "key", "pfx", "p12", "keystore", "jks", "kdbx", "ppk", "db", "sqlite", "sqlite3", "tfstate", "tfvars"];
const SECRET_STEMS: &[&str] =
    &["credentials", "credential", "secrets", "secret", "id_rsa", "id_ed25519", "id_ecdsa", "service-account", "service_account"];
/// Secret-looking names are only trusted when they are clearly source code.
const CODE_EXTENSIONS: &[&str] = &["ts", "tsx", "js", "jsx", "rs", "py", "go", "java", "kt", "cs", "rb", "php", "swift", "vue", "svelte"];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Survey {
    pub manifest: Manifest,
    pub commit: Option<String>,
    pub branch: Option<String>,
    pub dirty: bool,
    pub gaps: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Diff {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
    pub renamed: Vec<(String, String)>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.deleted.is_empty() && self.renamed.is_empty()
    }
}

fn is_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    name.starts_with(".env")
        || SECRET_EXTENSIONS.contains(&extension)
        || (SECRET_STEMS.contains(&stem) && !CODE_EXTENSIONS.contains(&extension))
}

pub fn is_git(root: &Path) -> bool {
    root.join(".git").exists()
}

/// Reads the permitted files under `root`, leaving out the folders in `skip`. With
/// `stage`, each file is copied as it was read. Fingerprints ignore the difference
/// between Windows and Unix line endings, so a checkout and a GitHub copy of the
/// same commit have the same manifest.
///
/// Called through `Repos::read`, which knows where a source's files are.
pub async fn survey(root: &Path, skip: &[String], stage: Option<&Path>) -> Result<Survey> {
    let root = root
        .canonicalize()
        .map_err(|_| Error::user(format!("{} is not available. The last scan is still shown.", root.display())))?;
    let mut survey = Survey::default();
    if is_git(&root) {
        survey.commit = git(&root, &["rev-parse", "HEAD"]).await;
        survey.branch = git(&root, &["branch", "--show-current"]).await.filter(|b| !b.is_empty());
        survey.dirty = git(&root, &["status", "--porcelain"]).await.is_some_and(|s| !s.is_empty());
    }
    let stage = stage.map(Path::to_path_buf);
    let skip = skip.iter().map(|folder| root.join(folder)).collect();
    tokio::task::spawn_blocking(move || walk(&root, skip, stage.as_deref(), survey))
        .await
        .map_err(|e| Error::user(format!("Reading the folder failed: {e}")))?
}

fn walk(root: &Path, skip: Vec<PathBuf>, stage: Option<&Path>, mut survey: Survey) -> Result<Survey> {
    let walker = WalkBuilder::new(root)
        .follow_links(false)
        .require_git(false)
        .filter_entry(move |entry| {
            let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
            entry.depth() == 0
                || !is_dir
                || !(SKIP_DIRS.contains(&entry.file_name().to_string_lossy().to_lowercase().as_str()) || skip.iter().any(|s| s == entry.path()))
        })
        .build();
    let mut withheld = 0;
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                survey.gaps.push(format!("Could not read part of the folder: {e}"));
                continue;
            }
        };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if SKIP_FILES.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        if is_secret(&name) {
            withheld += 1;
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| Error::user("A file resolved outside the selected folder."))?
            .to_string_lossy()
            .replace('\\', "/");
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE {
            survey.gaps.push(format!("{relative} was skipped because it is over 512 KB."));
            continue;
        }
        let bytes = match std::fs::read(entry.path()) {
            Ok(bytes) => bytes,
            Err(e) => {
                survey.gaps.push(format!("{relative} could not be read: {e}"));
                continue;
            }
        };
        if bytes.iter().take(8000).any(|b| *b == 0) {
            continue; // binary
        }
        let bytes = if name.eq_ignore_ascii_case("CLAUDE.md") {
            let Some(theirs) = inbox::founders_part(bytes) else { continue };
            theirs
        } else {
            bytes
        };
        if survey.manifest.len() == MAX_FILES {
            survey.gaps.push(format!("Only the first {MAX_FILES} files were read. Choose a narrower folder to cover the rest."));
            break;
        }
        if let Some(stage) = stage {
            let to = stage.join(&relative);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(to, &bytes)?;
        }
        survey.manifest.insert(relative, fingerprint(&bytes));
    }
    if withheld > 0 {
        survey.gaps.push(format!("{withheld} file(s) that may hold credentials or private data were not read."));
    }
    Ok(survey)
}

fn fingerprint(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    let mut rest = bytes;
    while let Some(at) = rest.windows(2).position(|pair| pair == b"\r\n") {
        hash.update(&rest[..at]);
        rest = &rest[at + 1..];
    }
    hash.update(rest);
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn diff(old: &Manifest, new: &Manifest) -> Diff {
    let mut result = Diff::default();
    let mut gone: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (path, print) in old.iter().filter(|(p, _)| !new.contains_key(*p)) {
        gone.entry(print).or_default().push(path);
    }
    for (path, print) in new {
        match old.get(path) {
            Some(before) if before == print => {}
            Some(_) => result.changed.push(path.clone()),
            // Same bytes under a new name: a rename, not a removal plus an addition.
            None => match gone.get_mut(print.as_str()).and_then(Vec::pop) {
                Some(from) => result.renamed.push((from.into(), path.clone())),
                None => result.added.push(path.clone()),
            },
        }
    }
    result.deleted = gone.into_values().flatten().map(String::from).collect();
    result.deleted.sort();
    result
}

/// Read-only git, with repository-configured programs switched off.
pub(crate) async fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut command = process::command("git");
    command.arg("-c").arg("core.fsmonitor=false").arg("-c").arg("core.hooksPath=").arg("--no-optional-locks");
    // canonicalize() yields a \\?\ path on Windows, which git does not accept.
    command.arg("-C").arg(root.to_string_lossy().trim_start_matches(r"\\?\")).args(args);
    let output = command.output().await.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}
