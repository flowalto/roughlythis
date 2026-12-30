//! Everything that knows about the Claude Code CLI. The rest of the app sees
//! `Agent`: a prompt and a schema in, a validated JSON value out.

use crate::error::{Error, Result};
use crate::process;
use serde::Serialize;
use serde_json::Value;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

pub struct Job {
    pub prompt: String,
    pub schema: Value,
    /// The only directory the agent may read. None means no file access.
    pub read_dir: Option<PathBuf>,
    pub web: bool,
    pub timeout: Duration,
}

/// Short, human progress such as "Reading src/Records.tsx".
pub type Progress = Arc<dyn Fn(String) + Send + Sync>;
pub type Pending<'a> = Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>>;

pub trait Agent: Send + Sync {
    fn run<'a>(&'a self, job: Job, progress: &'a Progress, cancel: &'a CancellationToken) -> Pending<'a>;
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub path: Option<String>,
    pub version: Option<String>,
    pub logged_in: bool,
    pub method: Option<String>,
    pub plan: Option<String>,
    /// What to do next, or what will be billed.
    pub notice: Option<String>,
}

pub struct ClaudeCli {
    /// App-owned directory for calls that read no files.
    workdir: PathBuf,
    configured: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

/// Set by an enclosing Claude Code session. Passing them on would tie our calls to it.
const SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
];

fn discover() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // Apps started from the desktop often miss the shell's PATH additions.
    dirs.extend(home.map(|h| h.join(".local").join("bin")));
    names.iter().find_map(|name| dirs.iter().map(|d| d.join(name)).find(|p| p.is_file()))
}

impl ClaudeCli {
    pub fn new(workdir: PathBuf, configured: impl Fn() -> Option<String> + Send + Sync + 'static) -> Self {
        ClaudeCli { workdir, configured: Box::new(configured) }
    }

    fn executable(&self) -> Result<PathBuf> {
        match (self.configured)().filter(|p| !p.trim().is_empty()) {
            Some(path) if Path::new(&path).is_file() => Ok(path.into()),
            Some(path) => Err(Error::user(format!("Claude Code was not found at {path}. Check the path in Settings."))),
            None => discover().ok_or_else(|| {
                Error::user("Claude Code is not installed, or its location is unknown. Install it or set its path in Settings.")
            }),
        }
    }

    fn command(&self) -> Result<tokio::process::Command> {
        let mut command = process::command(self.executable()?);
        for name in SESSION_VARS {
            command.env_remove(name);
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        Ok(command)
    }

    async fn ask(&self, args: &[&str]) -> Result<String> {
        let output = tokio::time::timeout(Duration::from_secs(20), self.command()?.args(args).output())
            .await
            .map_err(|_| Error::user("Claude Code did not respond within 20 seconds."))??;
        Ok(String::from_utf8_lossy(&output.stdout).into())
    }

    pub async fn connection(&self) -> Connection {
        let path = match self.executable() {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(e) => return Connection { notice: Some(e.to_string()), ..Default::default() },
        };
        let (version, status) = tokio::join!(self.ask(&["--version"]), self.ask(&["auth", "status"]));
        let mut found = Connection { path: Some(path), ..Default::default() };
        match version {
            Ok(version) => found.version = Some(version.trim().into()),
            Err(e) => {
                found.notice = Some(e.to_string());
                return found;
            }
        }
        let status: Value = status.ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let text = |key: &str| status[key].as_str().map(String::from);
        found.logged_in = status["loggedIn"].as_bool().unwrap_or(false);
        found.method = text("authMethod");
        found.plan = text("subscriptionType");
        found.notice = if !found.logged_in {
            Some("Claude Code is installed but not signed in. Run `claude auth login` in a terminal, then test again.".into())
        } else if found.method.as_deref() != Some("claude.ai") {
            Some("Claude Code is not using a Claude plan sign-in, so requests may be billed per use to an API account.".into())
        } else {
            None
        };
        found
    }

    async fn execute(&self, job: Job, progress: &Progress, cancel: &CancellationToken) -> Result<Value> {
        let mut tools = vec![];
        if job.read_dir.is_some() {
            tools.extend(["Read", "Glob", "Grep"]);
        }
        if job.web {
            tools.extend(["WebSearch", "WebFetch"]);
        }
        let mut command = self.command()?;
        command
            .arg("-p")
            // No shell, no edits, no settings or instructions from the material being
            // read, and file access confined to the working directory.
            .args(["--restricted", "--safe-mode", "--strict-mcp-config", "--permission-mode", "dontAsk"])
            .args(["--tools", &tools.join(",")])
            .args(["--no-session-persistence", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
            .args(["--json-schema", &job.schema.to_string()]);
        if job.web {
            command.args(["--allowedTools", "WebSearch,WebFetch"]);
        }
        std::fs::create_dir_all(&self.workdir)?;
        command.current_dir(job.read_dir.as_deref().unwrap_or(&self.workdir)).stdin(Stdio::piped());

        let mut child = command.spawn().map_err(|e| Error::user(format!("Claude Code could not be started: {e}")))?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let mut stderr = child.stderr.take().expect("stderr is piped");

        // Fed and drained together so neither side can fill a pipe and stall.
        let talk = async {
            let send = async {
                // A child that exits early closes the pipe; its own error says why.
                let _ = stdin.write_all(job.prompt.as_bytes()).await;
                drop(stdin);
            };
            let errors = async {
                let mut text = Vec::new();
                let _ = (&mut stderr).take(16 * 1024).read_to_end(&mut text).await;
                let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
                String::from_utf8_lossy(&text).into_owned()
            };
            let events = async {
                let mut lines = BufReader::new(stdout).lines();
                let mut result = None;
                while let Some(line) = lines.next_line().await? {
                    let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
                    if event["type"] == "result" {
                        result = Some(event);
                    } else {
                        describe(&event, job.read_dir.as_deref()).into_iter().for_each(|step| progress(step));
                    }
                }
                Ok::<_, std::io::Error>(result)
            };
            tokio::join!(send, errors, events)
        };
        let finished = tokio::select! {
            done = talk => Ok(done),
            _ = cancel.cancelled() => Err(Error::Cancelled),
            _ = tokio::time::sleep(job.timeout) => Err(Error::user(format!(
                "Claude Code took longer than {} minutes and was stopped. Nothing was changed.", job.timeout.as_secs() / 60
            ))),
        };
        let ((), stderr, result) = match finished {
            Ok(done) => done,
            Err(e) => {
                process::stop(&mut child).await;
                return Err(e);
            }
        };
        let _ = child.wait().await;
        interpret(result?, &stderr)
    }
}

/// Tool use, in words a founder would recognise. File paths are shown relative to
/// the staged copy, whose own location means nothing to anyone.
fn describe(event: &Value, root: Option<&Path>) -> Vec<String> {
    let blocks = event["message"]["content"].as_array().filter(|_| event["type"] == "assistant");
    let root = root.map(|r| format!("{}/", r.to_string_lossy().replace('\\', "/").trim_start_matches("//?/")));
    blocks.into_iter().flatten().filter_map(|block| {
        let text = |key: &str| block["input"][key].as_str();
        match block["name"].as_str()? {
            "Read" => {
                let path = text("file_path")?.replace('\\', "/");
                let short = root.as_deref().and_then(|r| path.strip_prefix(r)).unwrap_or(&path);
                Some(format!("Reading {short}"))
            }
            "Glob" | "Grep" => Some(format!("Looking for {}", text("pattern")?)),
            "WebSearch" => Some(format!("Searching the web: {}", text("query")?)),
            "WebFetch" => Some(format!("Reading {}", text("url")?)),
            "StructuredOutput" => Some("Writing up the result".into()),
            _ => None,
        }
    }).collect()
}

fn interpret(result: Option<Value>, stderr: &str) -> Result<Value> {
    let Some(mut result) = result else {
        let detail = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no details were given").trim().to_string();
        return Err(Error::user(format!("Claude Code stopped before answering: {detail}")));
    };
    if result["is_error"].as_bool().unwrap_or(false) || result["subtype"] != "success" {
        let detail = result["result"].as_str().filter(|r| !r.is_empty()).or(result["subtype"].as_str()).unwrap_or("unknown error");
        return Err(Error::user(format!("Claude Code reported a problem: {detail}")));
    }
    match result["structured_output"].take() {
        Value::Null => Err(Error::user("Claude Code answered without the structured result the app needs. Nothing was changed.")),
        value => Ok(value),
    }
}

impl Agent for ClaudeCli {
    fn run<'a>(&'a self, job: Job, progress: &'a Progress, cancel: &'a CancellationToken) -> Pending<'a> {
        Box::pin(self.execute(job, progress, cancel))
    }
}

/// Second check on our side of the boundary, whatever the agent claims.
/// Returns what does not fit, and where, up to a readable number of problems.
pub fn misfits(schema: &Value, value: &Value) -> Result<Vec<String>> {
    let validator = jsonschema::validator_for(schema).map_err(|e| Error::user(format!("Internal schema error: {e}")))?;
    Ok(validator.iter_errors(value).take(12).map(|e| {
        // An error quotes the whole value it is about, which can be most of the answer.
        let what: String = e.to_string().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
        format!("At {}: {what}", e.instance_path())
    }).collect())
}
