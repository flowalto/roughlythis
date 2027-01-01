//! Work left for the founder's coding agent, in their main folder. This is the only
//! code that writes outside the app's own data.
//!
//! Each piece of work is one directory, and which of `inbox`, `active` or `done` it
//! is in is its state. A rename is never seen half done, and no other file records the
//! state, because it could only disagree.
//!
//! Who has it is settled before the move, by making a `claim` directory inside it: that
//! fails if there is one. The rename cannot settle it. On Windows two at once can both
//! succeed, the second moving the directory to where it already is.
//!
//! Git ignores all of it. A checkout and its worktrees share this one inbox.

use crate::error::{Error, Result};
use crate::frames::{Element, Frame, FrameKind};
use crate::repos;
use crate::store::{Idea, Left, RoadmapItem, Source, Store, Strategy, new_id};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::ops::Range;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Held while work is sent or ideas are merged, so that neither can take an item away
/// from the other halfway. Nothing that holds it calls anything else that takes it.
static CHANGING: Mutex<()> = Mutex::new(());

const START: &str = "<!-- roughly-this:start -->";
const END: &str = "<!-- roughly-this:end -->";
/// Kept short and general, so the founder's file rarely has to change. The procedure
/// is in the inbox's own README.
const SECTION: &str = include_str!("../../prompts/inbox/section.md");
const GUIDE: &str = include_str!("../../prompts/inbox/guide.md");
const STATES: [&str; 3] = ["inbox", "active", "done"];

/// Where our section of a CLAUDE.md is. Anything but one whole section is an error,
/// because guessing where it ends could delete the founder's own words.
fn section(text: &str) -> Result<Option<Range<usize>>> {
    let (starts, ends) = (text.matches(START).count(), text.matches(END).count());
    match (starts, ends, text.find(START), text.find(END)) {
        (0, 0, ..) => Ok(None),
        (1, 1, Some(start), Some(end)) if start < end => Ok(Some(start..end + END.len())),
        _ => Err(Error::user("its Roughly This section is damaged. Remove what is left of it, including the two roughly-this comments, and try again.")),
    }
}

/// A CLAUDE.md as the founder wrote it, for a scan: what this app added is not a
/// change to the product. None if they wrote nothing. The exact reverse of adding the
/// section, line break before and after included, so adding it never reads as a change.
pub fn founders_part(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let at = match std::str::from_utf8(&bytes).map(section) {
        Ok(Ok(Some(at))) => at,
        _ => return Some(bytes),
    };
    let (before, after) = (&bytes[..at.start], &bytes[at.end..]);
    let before = before.strip_suffix(b"\n").map_or(before, |b| b.strip_suffix(b"\r").unwrap_or(b));
    let after = after.strip_prefix(b"\r\n").or(after.strip_prefix(b"\n")).unwrap_or(after);
    let theirs = [before, after].concat();
    (!theirs.is_empty()).then_some(theirs)
}

/// Adds or refreshes our section. Every byte outside it stays as it was.
fn update_claude_md(folder: &Path) -> Result<bool> {
    let path = folder.join("CLAUDE.md");
    let refuse = |why: String| Error::user(format!("{} was left alone: {why}", path.display()));
    let old = match fs::read(&path) {
        Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| refuse("it is not UTF-8 text.".into()))?),
        // A link to nowhere is not a missing file.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && fs::symlink_metadata(&path).is_err() => None,
        Err(e) => return Err(refuse(format!("it could not be read. {e}"))),
    };
    let was = old.as_deref().unwrap_or_default();
    let line = if was.contains("\r\n") { "\r\n" } else { "\n" };
    let ours = format!("{START}\n{}\n{END}", SECTION.replace("\r\n", "\n").trim()).replace('\n', line);
    let new = match section(was).map_err(|e| refuse(e.to_string()))? {
        Some(at) => format!("{}{ours}{}", &was[..at.start], &was[at.end..]),
        None if was.trim_start_matches('\u{feff}').is_empty() => format!("{was}{ours}{line}"),
        None => format!("{was}{line}{ours}{line}"),
    };
    if old.as_deref() == Some(new.as_str()) {
        return Ok(false);
    }
    // Written beside the real file, so that a link to it stays a link.
    let real = if old.is_some() { path.canonicalize()? } else { path.clone() };
    let mut draft = tempfile::NamedTempFile::new_in(real.parent().unwrap_or(folder))?;
    draft.write_all(new.as_bytes())?;
    draft.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&real).map_or(0o644, |m| m.permissions().mode());
        fs::set_permissions(draft.path(), fs::Permissions::from_mode(mode))?;
    }
    draft.persist(&real).map_err(|e| refuse(format!("it could not be written. {}", e.error)))?;
    Ok(true)
}

/// Makes a folder ready for work to be left in it. True if its CLAUDE.md changed.
pub fn set_up(folder: &Path) -> Result<bool> {
    if !folder.is_dir() {
        return Err(Error::user(format!("{} is not available.", folder.display())));
    }
    // First, because it is what can be refused.
    let changed = update_claude_md(folder)?;
    let root = folder.join(".roughlythis");
    for state in STATES {
        fs::create_dir_all(root.join(state))?;
    }
    if !root.join(".gitignore").exists() {
        fs::write(root.join(".gitignore"), "*\n")?;
    }
    if fs::read(root.join("README.md")).ok().as_deref() != Some(GUIDE.as_bytes()) {
        fs::write(root.join("README.md"), GUIDE)?;
    }
    Ok(changed)
}

/// A directory name people can recognise and nothing else can have, so that moving it
/// never lands on another.
pub fn name(title: &str, id: &str) -> String {
    let words: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    let mut name = String::new();
    for word in words.split_whitespace() {
        if name.len() + word.len() > 40 {
            break;
        }
        name.push_str(word);
        name.push('-');
    }
    name + &id[id.len().saturating_sub(6)..]
}

/// Windows refuses to rename a directory while something, often a virus scanner, is
/// looking at a file in it.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..10 {
        match fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && from.exists() => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
    fs::rename(from, to)
}

/// The files of one piece of work, by path inside its directory.
type Files = Vec<(String, Vec<u8>)>;

/// Leaves work in the inbox, all of it or none. Every piece is written elsewhere and
/// moved in whole, so an agent never finds half of one.
pub fn leave(folder: &Path, works: &[(String, Files)]) -> Result<()> {
    let root = folder.join(".roughlythis");
    let draft = |name: &str| root.join(format!(".new-{name}"));
    let mut moved = 0;
    let mut write = || -> Result<()> {
        for (name, files) in works {
            for (file, bytes) in files {
                let path = draft(name).join(file);
                fs::create_dir_all(path.parent().unwrap_or(&root))?;
                fs::write(path, bytes)?;
            }
        }
        for (name, _) in works {
            rename(&draft(name), &root.join("inbox").join(name))?;
            moved += 1;
        }
        Ok(())
    };
    let written = write();
    if written.is_err() {
        works[..moved].iter().for_each(|(name, _)| withdraw(folder, name));
        works[moved..].iter().for_each(|(name, _)| {
            let _ = fs::remove_dir_all(draft(name));
        });
    }
    written
}

/// Takes work back out of the inbox, unless an agent already has it. Claimed first, as
/// an agent would, so that it is never pulled from under one.
pub fn withdraw(folder: &Path, name: &str) {
    let root = folder.join(".roughlythis");
    let (at, out) = (root.join("inbox").join(name), root.join(format!(".old-{name}")));
    if fs::create_dir(at.join("claim")).is_ok() && rename(&at, &out).is_ok() {
        let _ = fs::remove_dir_all(out);
    }
}

/// Where a piece of work is now, and what the agent wrote about it. None if someone
/// removed it.
pub fn find(folder: &Path, name: &str) -> Option<(&'static str, Option<String>)> {
    let root = folder.join(".roughlythis");
    STATES.into_iter().find_map(|state| {
        let at = root.join(state).join(name);
        let result = || fs::read(at.join("result.md")).ok().map(|b| String::from_utf8_lossy(&b[..b.len().min(64 * 1024)]).trim().to_string());
        at.is_dir().then(|| (state, result().filter(|t| !t.is_empty())))
    })
}

/// What was sent to the coding agent and where it is now, by item.
pub fn progress(store: &Store, product: &str) -> Result<HashMap<String, Progress>> {
    let sources = store.sources(product)?;
    let found = store.sent(product)?.into_iter().filter_map(|s| {
        // Not only the main folder: it may have changed since this was sent.
        let (state, result) = sources.iter().filter_map(repos::folder).find_map(|folder| find(folder, &s.folder))?;
        Some((s.item, Progress { state, result, sent_at: s.at, changed: s.changed }))
    });
    Ok(found.collect())
}

/// Makes one idea part of another, unless the coding agent has it: that work would go
/// on, or come back, with nothing in the plan to show it on.
pub fn merge(store: &Store, product: &str, id: &str, into: &str) -> Result<()> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let sent = progress(store, product)?;
    if store.roadmap(product)?.iter().any(|i| i.idea_id.as_deref() == Some(id) && sent.contains_key(&i.id)) {
        return Err(Error::user("This one was sent to Claude Code, so it has to stay. Merge the other one into it instead."));
    }
    store.merge_idea(product, id, into)
}

/// Makes a source's folder the one the coding agent gets its work in, and returns it
/// if its CLAUDE.md changed. A folder that cannot be set up is not chosen.
pub fn use_as_main(store: &Store, product: &str, id: &str) -> Result<Option<String>> {
    let source = store.source(product, id)?;
    let folder = repos::folder(&source).ok_or_else(|| Error::user("This source has no folder on this computer yet."))?;
    let changed = set_up(folder)?;
    store.set_main_source(product, id)?;
    Ok(changed.then_some(source.path))
}

/// An item the founder is sending, with the prompt as they see it.
#[derive(Debug, Deserialize)]
pub struct Sending {
    pub id: String,
    pub handoff: String,
    pub prompt: String,
    pub pictures: Vec<Picture>,
}

/// Leaves one item or several for the coding agent, in the order of the plan: all of
/// them, or none. Returns the folder if its CLAUDE.md changed.
pub fn send(store: &Store, product: &str, items: &[Sending]) -> Result<Option<String>> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let plan = store.roadmap(product)?;
    let mut sending = vec![];
    for s in items {
        let at = plan.iter().position(|i| i.id == s.id).ok_or_else(|| Error::user("That plan item no longer exists."))?;
        let item = &plan[at];
        if s.prompt.trim().is_empty() {
            return Err(Error::user("The prompt cannot be empty."));
        }
        if item.handoff.as_ref().is_none_or(|h| h.id != s.handoff) {
            return Err(Error::user(format!("The plan for \"{}\" changed while you were looking at it, so nothing was sent. Check it and send again.", item.title)));
        }
        sending.push((item.milestone.unwrap_or(i64::MAX), at, item, s));
    }
    sending.sort_by_key(|(milestone, at, ..)| (*milestone, *at));

    let sources = store.sources(product)?;
    let folders: Vec<&Source> = sources.iter().filter(|s| repos::folder(s).is_some()).collect();
    let main = match (sources.iter().find(|s| s.main), folders.as_slice()) {
        (Some(main), _) => main,
        (None, [only]) => only,
        (None, []) => return Err(Error::user("Your coding agent has no folder to find this in. Add the one it works in, in Sources.")),
        (None, _) => return Err(Error::user("Choose the folder your coding agent works in first, in Sources.")),
    };
    let folder = Path::new(&main.path);

    let strategy = store.strategy(product)?;
    let sent = store.now(product)?;
    // New every time: an earlier copy of an item may be anywhere in the inbox.
    let names: Vec<String> = sending.iter().map(|(_, _, item, _)| name(&item.title, &new_id("snt"))).collect();
    let batch = new_id("bat");
    let (mut works, mut left) = (vec![], vec![]);
    for (n, (_, _, item, s)) in sending.iter().enumerate() {
        let idea = item.idea_id.as_deref().map(|id| store.idea(product, id)).transpose()?;
        let said = match &idea {
            Some(idea) => store.said_of(product, idea)?,
            None => store.said(product, &item.id)?,
        };
        let files = files(&Work {
            item,
            idea: idea.as_ref(),
            said: &said,
            product: &strategy,
            place: n,
            names: &names,
            batch: &batch,
            prompt: &s.prompt,
            sent: &sent,
            pictures: &s.pictures,
        })?;
        works.push((names[n].clone(), files));
        left.push(Left { handoff: &s.handoff, prompt: &s.prompt, folder: &names[n] });
    }

    let mut before = store.sent(product)?;
    before.retain(|b| items.iter().any(|s| s.id == b.item));
    let changed = use_as_main(store, product, &main.id)?;
    leave(folder, &works)?;
    if let Err(e) = store.mark_sent(product, &left, &sent) {
        names.iter().for_each(|name| withdraw(folder, name));
        return Err(e);
    }
    // One that nobody took is replaced. One that was taken stays with whoever has it.
    // It may be in another folder, if the main one has changed since.
    for b in before {
        folders.iter().for_each(|s| withdraw(Path::new(&s.path), &b.folder));
    }
    Ok(changed)
}

/// One screen, drawn by the interface.
#[derive(Debug, Deserialize)]
pub struct Picture {
    /// The frame it shows.
    pub key: String,
    pub png: Vec<u8>,
}

/// Everything the agent is given.
struct Work<'a> {
    item: &'a RoadmapItem,
    idea: Option<&'a Idea>,
    said: &'a [String],
    product: &'a Strategy,
    /// The directories of everything sent together, in the order to build it. A
    /// directory's name is also the id of the work in it.
    names: &'a [String],
    /// Which of them this is.
    place: usize,
    batch: &'a str,
    prompt: &'a str,
    sent: &'a str,
    pictures: &'a [Picture],
}

fn pins(elements: &[Element]) -> Vec<&str> {
    elements
        .iter()
        .flat_map(|e| match e {
            Element::Pin { text } => vec![text.as_str()],
            Element::Columns { columns } => columns.iter().flat_map(|c| pins(&c.children)).collect(),
            Element::Group { children, .. } | Element::Dialog { children, .. } => pins(children),
            _ => vec![],
        })
        .collect()
}

fn lines(list: &serde_json::Value) -> impl Iterator<Item = &str> {
    list.as_array().into_iter().flatten().filter_map(|v| v.as_str())
}

fn files(work: &Work<'_>) -> Result<Files> {
    let Work { item, idea, product, names, place, .. } = work;
    let mut out = vec![];

    // JSON strings are also YAML strings.
    let mut brief = format!("---\ntitle: {}\nwork: {}\nitem: {}\nsent: {}\n", serde_json::to_string(&item.title)?, names[*place], item.id, work.sent);
    if names.len() > 1 {
        brief.push_str(&format!("batch: {}\nplace: {} of {}\nbatch_order:\n", work.batch, place + 1, names.len()));
        names.iter().for_each(|name| brief.push_str(&format!("  - {name}\n")));
    }
    brief.push_str(&format!("---\n\n{}\n", work.prompt.trim()));
    brief.push_str("\n---\n\n[background.md](background.md) has the reasons behind this and what the founder said about it.\n");
    if !item.frames.is_empty() {
        brief.push_str("\n## Wireframes\n\nThey show what goes where, in outline. Keep the product's own look. `wireframes/frames.json` has the exact words, and where each control leads.\n\n");
        for (n, Frame { key, name, goal, kind, elements, .. }) in item.frames.iter().enumerate() {
            let n = n + 1;
            let today = if *kind == FrameKind::Existing { " (as it is today)" } else { "" };
            match work.pictures.iter().find(|p| p.key == *key) {
                Some(picture) => {
                    let file = format!("wireframes/{n}.png");
                    brief.push_str(&format!("{n}. [{name}]({file}){today}: {goal}\n"));
                    out.push((file, picture.png.clone()));
                }
                None => brief.push_str(&format!("{n}. {name}{today}: {goal} No picture could be made of this one.\n")),
            }
            for (p, note) in pins(elements).iter().enumerate() {
                brief.push_str(&format!("   - Pin {}: {note}\n", p + 1));
            }
        }
        out.push(("wireframes/frames.json".into(), serde_json::to_vec_pretty(&item.frames)?));
    }

    let mut back = format!("# Background: {}\n", item.title);
    let mut add = |title: &str, body: String| {
        if !body.trim().is_empty() {
            back.push_str(&format!("\n## {title}\n\n{}\n", body.trim()));
        }
    };
    let bullets = |all: Vec<String>| all.iter().map(|t| format!("- {t}\n")).collect::<String>();
    let labelled = |all: &[(&str, &str)]| bullets(all.iter().filter(|(_, t)| !t.is_empty()).map(|(l, t)| format!("{l}: {t}")).collect());
    add("The customer", item.story.clone());
    add("What gets built", bullets(lines(&item.builds).map(String::from).collect()));
    add("The bet", labelled(&[("Worked if", &item.worked_if), ("Stop if", &item.stop_if), ("Risk", &item.risk)]));
    add("Files it probably touches", bullets(lines(&item.files).map(|f| format!("`{f}`")).collect()));
    if let Some(idea) = idea {
        if idea.judged_at.is_some() {
            let mut why = vec![idea.take.clone()];
            for r in idea.reasons.as_array().into_iter().flatten() {
                why.push(format!("{} (from: {})", r["text"].as_str().unwrap_or_default(), r["basis"].as_str().unwrap_or_default()));
            }
            add("Why this", bullets(why) + &labelled(&[("Against it", &idea.against)]));
        }
        add(if idea.origin == "founder" { "The idea, in the founder's words" } else { "The idea" }, idea.original.clone());
        for m in &idea.merged {
            add(&format!("Also part of it{}: {}", if m.origin == "founder" { ", in the founder's words" } else { "" }, m.title), m.original.clone());
        }
    }
    add("What the founder said about it", bullets(work.said.iter().map(|s| s.replace('\n', "\n  ")).collect()));
    add(&format!("The product: {}", product.name), [product.description.as_str(), product.overview.as_str()].join("\n\n"));
    add("What it should be best at", bullets(product.priorities.iter().filter(|p| p.status == "approved").map(|p| p.title.clone()).collect()));

    out.push(("background.md".into(), back.into_bytes()));
    out.push(("brief.md".into(), brief.into_bytes()));
    Ok(out)
}

/// How a piece of work the founder sent is getting on.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `inbox`, `active` or `done`.
    pub state: &'static str,
    pub result: Option<String>,
    pub sent_at: String,
    /// The plan or the prompt changed after it was sent.
    pub changed: bool,
}
