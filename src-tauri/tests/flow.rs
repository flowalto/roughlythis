//! Roughly This looking at itself, end to end: real SQLite, real files, real git,
//! scripted agent answers. Nothing outside the test's own temp directory is touched.

use roughly_this_lib::agent::{Agent, Job, Pending, Progress};
use roughly_this_lib::error::Error;
use roughly_this_lib::inbox::{self, Sending};
use roughly_this_lib::pm::{Pm, ScanOutcome, Target};
use roughly_this_lib::repos::{self, Repos};
use roughly_this_lib::store::Store;
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

type Script = Box<dyn FnOnce(&Job) -> Value + Send>;

#[derive(Default)]
struct Scripted {
    answers: Mutex<VecDeque<Script>>,
}

impl Scripted {
    fn then(&self, answer: impl FnOnce(&Job) -> Value + Send + 'static) {
        self.answers.lock().unwrap().push_back(Box::new(answer));
    }
    fn pending(&self) -> usize {
        self.answers.lock().unwrap().len()
    }
}

impl Agent for Scripted {
    fn run<'a>(&'a self, job: Job, _: &'a Progress, _: &'a CancellationToken) -> Pending<'a> {
        let script = self.answers.lock().unwrap().pop_front().expect("an unexpected model call was made");
        Box::pin(async move { Ok(script(&job)) })
    }
}

struct Bench {
    _dir: tempfile::TempDir,
    data: PathBuf,
    repo: PathBuf,
    repos: Repos,
    store: Store,
    agent: Scripted,
}

/// Roughly This, cut down to what a scan needs. Not the live source, so that a change to
/// the app never breaks a test about scanning.
const SAMPLE: &[(&str, &str)] = &[
    ("README.md", "# Roughly This\n\nA product manager for founders who already use a coding agent.\n"),
    ("docs/notes.md", "# Notes\n\nNobody has installed it yet.\n"),
    ("src/App.tsx", "export const App = () => (\n  <Routes>\n    <Ideas />\n    <Plan />\n  </Routes>\n);\n"),
    ("src/features/Ideas.tsx", "export const Ideas = () => <h1>Ideas</h1>;\n"),
    ("src/features/Plan.tsx", "export const Plan = () => <h1>Plan</h1>;\n"),
    ("src-tauri/src/pm.rs", "pub fn review() {}\n"),
];
const LINKED_IDEAS: &str = "export const Ideas = () => <><h1>Ideas</h1><a href=\"/plan\">In the plan</a></>;\n";

fn git(repo: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=Sample", "-c", "user.email=sample@example.invalid", "-c", "commit.gpgsign=false"];
    let done = Command::new("git").arg("-C").arg(repo).args(identity).args(args).output().unwrap();
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (data, repo) = (dir.path().join("data"), dir.path().join("roughlythis"));
        for (path, text) in SAMPLE {
            let path = repo.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::write(repo.join(".env"), "GITHUB_TOKEN=do-not-read").unwrap();
        std::fs::write(repo.join("credentials.json"), "{\"token\":\"do-not-read\"}").unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "Roughly This"]);
        // Stands in for GitHub, so nothing leaves the machine.
        let repos = Repos::new(data.clone(), dir.path().join("hub").to_string_lossy());
        Bench { store: Store::new(&data).unwrap(), _dir: dir, data, repo, repos, agent: Scripted::default() }
    }
    fn pm(&self) -> Pm<'_> {
        Pm { store: &self.store, agent: &self.agent, repos: &self.repos, progress: Arc::new(|_| {}), cancel: CancellationToken::new() }
    }
    fn reopen(&mut self) {
        self.store = Store::new(&self.data).unwrap();
    }
}

fn refs(path: &str) -> Value {
    json!([{"path": path, "symbol": ""}])
}

fn nothing() -> Value {
    json!({"overview": null, "features": [], "screens": [], "journeys": [], "retired": [], "conflicts": [], "changes": [], "gaps": []})
}

fn screen(id: &str, name: &str, route: &str, from: &str, file: &str, features: Value, elements: Value) -> Value {
    json!({"id": id, "parentId": null, "name": name, "route": route, "purpose": format!("{name} page"), "audience": "Everyone",
           "reachedFrom": from, "elements": elements, "featureIds": features, "refs": refs(file)})
}

fn journey(id: &str, steps: Value) -> Value {
    json!({"id": id, "name": "Get a prompt for an idea", "actor": "Founder", "goal": "Hand work to a coding agent", "trigger": "An idea is worth building",
           "success": "Prompt copied", "recovery": "The last good plan is kept", "steps": steps, "refs": refs("src/features/Plan.tsx")})
}

fn first_scan() -> Value {
    json!({
        "overview": "A product manager that ranks a founder's ideas and plans them.",
        "features": [
            {"id": "new_plan", "parentId": null, "name": "Plan the work", "purpose": "See what gets built when", "behaviour": "Lists items by milestone",
             "audience": "Beginners", "availability": "Everyone", "refs": refs("src/features/Plan.tsx")},
            {"id": "new_move", "parentId": "new_plan", "name": "Move work to another milestone", "purpose": "Change what comes first", "behaviour": "Drag a card or use its menu",
             "audience": "Beginners", "availability": "Everyone", "refs": refs("src/features/Plan.tsx")}
        ],
        "screens": [
            screen("new_ideas", "Ideas", "/ideas", "Main menu", "src/features/Ideas.tsx", json!([]),
                   json!([{"kind": "link", "label": "Look again", "detail": "", "required": false}])),
            screen("new_board", "Plan", "/plan", "Main menu only", "src/features/Plan.tsx", json!(["new_plan", "new_move"]),
                   json!([{"kind": "field", "label": "When", "detail": "", "required": true}]))
        ],
        "journeys": [journey("new_prompt", json!([{"screenId": "new_board", "action": "Open Plan from the menu, then the item", "result": "Prompt shown"}]))],
        "retired": [], "conflicts": [], "changes": [], "gaps": []
    })
}

#[tokio::test]
async fn roughly_this_flow() {
    let mut b = Bench::new();
    let product = b.store.create_product("Roughly This", "A product manager for founders with a coding agent").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();

    // 1. Scan. The agent is given a copy without credentials.
    b.agent.then(|job| {
        let dir = job.read_dir.as_ref().unwrap();
        assert!(dir.join("src/features/Plan.tsx").exists());
        assert!(!dir.join(".env").exists() && !dir.join("credentials.json").exists() && !dir.join(".git").exists());
        assert!(!job.prompt.contains("do-not-read"));
        first_scan()
    });
    assert!(matches!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Updated { .. }));

    // 2. Strategy: proposed by the PM, approved only by the founder.
    b.agent.then(|job| {
        assert!(job.read_dir.as_ref().unwrap().join("source-1/docs").exists(), "documents reach the strategy");
        json!({"priorities": [{"title": "Get from a rough idea to a usable prompt", "beneficiary": "Founders", "test": "t", "tradeoff": "x", "rationale": "r"}]})
    });
    b.pm().propose_strategy(&product).await.unwrap();
    let proposed = b.store.strategy(&product).unwrap().priorities.remove(0);
    assert_eq!(proposed.status, "proposed");
    b.store.decide_priority(&product, &proposed.id, proposed.revision, true, None).unwrap();

    // 3. A correction in chat lands on the selected record and survives a restart.
    let plan = b.store.knowledge(&product).unwrap().screens.into_iter().find(|s| s.name == "Plan").unwrap();
    b.agent.then(|_| json!({"reply": "Changed.", "corrections": [{"field": "audience", "value": "Founders who already ship with a coding agent"}]}));
    let selected = Target { id: plan.id.clone(), label: "Selected".into(), focus: None };
    b.pm().chat(&product, &selected, "They already ship with a coding agent").await.unwrap();
    b.reopen();
    let find = |b: &Bench| b.store.knowledge(&product).unwrap().screens.into_iter().find(|s| s.id == plan.id).unwrap();
    assert_eq!(find(&b).audience, "Founders who already ship with a coding agent");

    // 4a. Nothing changed: no model call (the script queue is empty) and no new records.
    assert_eq!(b.agent.pending(), 0);
    assert_eq!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Unchanged);

    // 4b. The plan is now linked from Ideas.
    std::fs::write(b.repo.join("src/features/Ideas.tsx"), LINKED_IDEAS).unwrap();
    let prompt = b.store.knowledge(&product).unwrap().journeys.remove(0);
    let (plan_id, prompt_id) = (plan.id.clone(), prompt.id.clone());
    b.agent.then(move |job| {
        assert!(job.prompt.contains("\"changed\": [\n    \"src/features/Ideas.tsx\"\n  ]"));
        let mut p = nothing();
        p["screens"] = json!([screen(&plan_id, "Plan", "/plan", "Ideas, or the main menu", "src/features/Plan.tsx", json!([]), json!([]))]);
        p["journeys"] = json!([journey(&prompt_id, json!([{"screenId": plan_id, "action": "Choose In the plan on Ideas", "result": "Prompt shown"}]))]);
        // The model wrongly offers an existing feature as new: must not duplicate.
        p["features"] = json!([{"id": "new_again", "parentId": null, "name": "Plan the work", "purpose": "See what gets built when",
            "behaviour": "Lists items", "audience": "Beginners", "availability": "Everyone", "refs": refs("src/features/Plan.tsx")}]);
        p["changes"] = json!(["An item can now be opened from Ideas."]);
        p
    });
    b.pm().scan(&product, &source).await.unwrap();
    let known = b.store.knowledge(&product).unwrap();
    assert_eq!((known.features.len(), known.screens.len(), known.journeys.len()), (2, 2, 1), "no duplicates");
    assert_eq!(known.journeys[0].id, prompt.id);
    assert!(known.journeys[0].steps[0].action.contains("In the plan"));
    assert_eq!(find(&b).audience, "Founders who already ship with a coding agent", "correction outlives the rescan");
    assert_eq!(b.store.strategy(&product).unwrap().priorities[0].status, "approved");

    // 5. The folder and its GitHub repository are one source, whichever came first.
    let here = b.repo.to_string_lossy().to_string();
    let hub = b.repo.with_file_name("hub").join("flowalto/roughlythis.git");
    std::fs::create_dir_all(&hub).unwrap();
    git(&hub, &["init", "-q", "--bare"]);
    git(&b.repo, &["add", "."]);
    git(&b.repo, &["commit", "-q", "--allow-empty", "-m", "Release"]);
    git(&b.repo, &["push", "-q", &hub.to_string_lossy(), "HEAD"]);
    git(&b.repo, &["remote", "add", "origin", "git@github.com:Flowalto/RoughlyThis.git"]);
    let linked = b.store.create_product("Linked", "").unwrap().id;
    let id = b.store.add_github_source(&linked, "flowalto/roughlythis").unwrap();
    assert_eq!(b.store.add_source(&linked, "git", &here, repos::detect(&b.repo).await.as_deref()).unwrap(), id);
    assert_eq!(b.store.add_github_source(&linked, "Flowalto/roughlythis").unwrap(), id);
    let choose = |reads: &str, skip: &[&str]| {
        b.store.set_source(&linked, &id, reads, None, &skip.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        b.store.source(&linked, &id).unwrap()
    };

    assert!(b.repos.missing("flowalto/roughlythis").await.is_none());
    assert!(b.repos.missing("flowalto/typo").await.is_some(), "a wrong name never becomes a source");

    // Same commit, same fingerprints, even if this checkout has Windows line endings.
    let app = std::fs::read_to_string(b.repo.join("src/App.tsx")).unwrap().replace("\r\n", "\n");
    std::fs::write(b.repo.join("src/App.tsx"), app.replace('\n', "\r\n")).unwrap();
    let local = b.repos.read(&choose("local", &[]), None).await.unwrap();
    let github = b.repos.read(&choose("github", &[]), None).await.unwrap();
    assert_eq!((&local.manifest, &local.commit), (&github.manifest, &github.commit));
    assert!(!github.manifest.contains_key(".env") && !github.manifest.contains_key("credentials.json"), "committed secrets are withheld too");
    std::fs::write(b.repo.join("src/App.tsx"), app).unwrap();

    // Each side moves on by itself.
    let other = b.repo.with_file_name("other");
    git(b.repo.parent().unwrap(), &["clone", "-q", &hub.to_string_lossy(), "other"]);
    std::fs::write(other.join("docs/notes.md"), "Three founders installed it").unwrap();
    git(&other, &["commit", "-qam", "First installs"]);
    git(&other, &["push", "-q", "origin", "HEAD"]);
    std::fs::write(b.repo.join("src/local.ts"), "export {}").unwrap();
    git(&b.repo, &["add", "src/local.ts"]);
    git(&b.repo, &["commit", "-qm", "Not pushed"]);
    std::fs::write(b.repo.join("src/draft.ts"), "export {}").unwrap();
    let link = b.repos.compare(&choose("local", &[]), true).await;
    assert_eq!((link.ahead, link.behind, link.problem), (1, 1, None));
    assert_eq!((link.incoming, link.outgoing, link.uncommitted), (vec!["docs/notes.md".into()], vec!["src/local.ts".into()], vec!["src/draft.ts".to_string()]));

    // One copy is read, never a blend, and folders left out stay out.
    let github = b.repos.read(&choose("github", &["src-tauri"]), None).await.unwrap();
    assert_eq!(github.commit, link.github.map(|tip| tip.commit));
    assert!(!github.manifest.contains_key("src/local.ts") && github.manifest.contains_key("docs/notes.md"));
    assert!(!github.manifest.keys().any(|path| path.starts_with("src-tauri/")));
}

#[tokio::test]
async fn bad_scans_leave_the_last_good_state() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();
    b.agent.then(|_| first_scan());
    b.pm().scan(&product, &source).await.unwrap();
    let good = serde_json::to_value(b.store.knowledge(&product).unwrap()).unwrap();
    let baseline = b.store.baseline(&product, &source).unwrap();
    let unchanged = |b: &Bench| {
        assert_eq!(serde_json::to_value(b.store.knowledge(&product).unwrap()).unwrap(), good);
        assert_eq!(b.store.baseline(&product, &source).unwrap(), baseline);
    };
    std::fs::write(b.repo.join("src/note.ts"), "export const note = 1;").unwrap();

    // Wrong shape.
    b.agent.then(|_| json!({"features": "lots"}));
    assert!(b.pm().scan(&product, &source).await.is_err());
    unchanged(&b);

    // Right shape, but a good record followed by a link to nowhere: all or nothing.
    b.agent.then(|_| {
        let mut p = nothing();
        p["screens"] = json!([screen("new_ok", "Fine", "/fine", "", "src/App.tsx", json!([]), json!([])), screen("new_bad", "Bad", "/bad", "", "src/App.tsx", json!(["fea_missing"]), json!([]))]);
        p
    });
    assert!(b.pm().scan(&product, &source).await.is_err());
    unchanged(&b);

    // Cancelled while the files were being read: the agent is never asked.
    let pm = b.pm();
    let stop = pm.cancel.clone();
    b.agent.then(move |_| {
        stop.cancel();
        nothing()
    });
    let early = b.pm();
    early.cancel.cancel();
    assert!(matches!(early.scan(&product, &source).await, Err(Error::Cancelled)));
    assert_eq!(b.agent.pending(), 1);
    // Cancelled while the agent was working.
    assert!(matches!(pm.scan(&product, &source).await, Err(Error::Cancelled)));
    assert_eq!(b.agent.pending(), 0);
    unchanged(&b);

    // Retiring something whose files did not change is refused.
    let editor = b.store.knowledge(&product).unwrap().features[1].id.clone();
    b.agent.then(move |_| {
        let mut p = nothing();
        p["retired"] = json!([{"id": editor, "reason": "Looks unused"}]);
        p
    });
    b.pm().scan(&product, &source).await.unwrap();
    assert_eq!(serde_json::to_value(b.store.knowledge(&product).unwrap()).unwrap(), good);
    assert!(b.store.sources(&product).unwrap()[0].last_scan.as_ref().unwrap().gaps.iter().any(|g| g.contains("Looks unused")));

    // The folder disappears: dated evidence stays.
    std::fs::rename(&b.repo, b.repo.with_extension("moved")).unwrap();
    assert!(b.pm().scan(&product, &source).await.is_err());
    assert_eq!(serde_json::to_value(b.store.knowledge(&product).unwrap()).unwrap(), good);
}

#[tokio::test]
async fn a_moved_file_changes_references_only() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();
    b.agent.then(|_| first_scan());
    b.pm().scan(&product, &source).await.unwrap();
    let feature = b.store.knowledge(&product).unwrap().features[1].clone();
    b.store.correct(&product, &feature.id, "audience", "Administrators", "").unwrap();

    std::fs::rename(b.repo.join("src/features/Plan.tsx"), b.repo.join("src/features/Board.tsx")).unwrap();
    b.agent.then(|_| nothing());
    assert_eq!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Updated { changes: vec![], affected: 0 });
    let now = b.store.knowledge(&product).unwrap().features[1].clone();
    assert_eq!((now.id, now.audience.as_str(), now.refs[0].path.as_str()), (feature.id, "Administrators", "src/features/Board.tsx"));
}

/// Scripts one review and runs it. Ideas are named by title: each milestone lists the
/// ideas to build in it, and one that does not exist yet becomes the PM's own.
async fn review(b: &Bench, product: &str, milestones: &[&[&str]], tasks: &[&str]) {
    let open: Vec<_> = b.store.ideas(product).unwrap().into_iter().filter(|i| i.open && !i.built).collect();
    let mut named: Vec<(String, String)> = open.into_iter().map(|i| (i.title, i.id)).collect();
    for title in milestones.iter().copied().flatten() {
        if !named.iter().any(|(t, _)| t == title) {
            named.push((title.to_string(), format!("new_{}", named.len())));
        }
    }
    let id = |title: &str| named.iter().find(|(t, _)| t == title).unwrap().1.clone();
    let answer = json!({
        "headline": "Prove it, then sell it",
        "ideas": named.iter().map(|(title, id)| json!({"id": id, "title": title, "take": "Yes.", "reasons": [{"basis": "guess", "text": "It helps"}],
            "against": "It takes time", "size": "quick", "recordIds": []})).collect::<Vec<_>>(),
        "milestones": milestones.iter().enumerate().map(|(n, ideas)| json!({"title": format!("Milestone {}", n + 1), "proof": "Someone does it",
            "ideaIds": ideas.iter().map(|t| id(t)).collect::<Vec<_>>(),
            "founderTasks": if n == 0 { tasks.iter().map(|t| json!({"title": t, "note": "Ask"})).collect() } else { vec![] }})).collect::<Vec<_>>()
    });
    b.agent.then(|_| answer);
    b.pm().review(product, "").await.unwrap();
    assert_eq!(b.agent.pending(), 0);
}

#[tokio::test]
async fn milestones_have_no_dates() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    b.store.add_idea(&product, "Alpha").unwrap();
    review(&b, &product, &[&["Alpha"], &["Bravo"]], &["Call Ann"]).await;
    let state = |b: &Bench| json!([b.store.board(&product).unwrap(), b.store.roadmap(&product).unwrap(), b.store.ideas(&product).unwrap()]);
    let good = state(&b);
    assert_eq!(good[0]["milestones"], json!([
        {"position": 0, "title": "Milestone 1", "proof": "Someone does it"}, {"position": 1, "title": "Milestone 2", "proof": "Someone does it"}
    ]));

    // An answer that has one anyway is sent back once, then refused.
    let dated = |job: &Job| {
        assert!(!job.schema.to_string().contains("\"due\""));
        json!({"headline": "Dated", "ideas": [], "milestones": [{"title": "Soon", "proof": "It ships", "due": "2099-01-01", "ideaIds": [], "founderTasks": []}]})
    };
    b.agent.then(dated);
    b.agent.then(move |job| {
        assert!(job.prompt.contains("# Correct your answer") && job.prompt.contains("due"));
        dated(job)
    });
    assert!(b.pm().review(&product, "").await.is_err());
    assert_eq!(b.agent.pending(), 0);
    assert_eq!(state(&b), good);
}

/// A database as version 4 left it, dates included.
#[test]
fn a_plan_with_dates_opens_without_them() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let path = b.data.join("products").join(&product).join("product.db");
    std::fs::remove_file(&path).unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    for sql in [
        include_str!("../src/store/product.sql"),
        include_str!("../src/store/product_002.sql"),
        include_str!("../src/store/product_003.sql"),
        include_str!("../src/store/product_004.sql"),
    ] {
        old.execute_batch(sql).unwrap();
    }
    old.execute_batch(
        "PRAGMA user_version=4;
         INSERT INTO product (id,name,description,created_at,headline,reviewed_at) VALUES ('prd_1','Roughly This','','2026-12-27','Prove it','2026-12-28');
         INSERT INTO ideas (id,original,origin,title,status,position,created_at) VALUES ('ide_a','Alpha','founder','Alpha','inbox',1,'2026-12-27'), ('ide_b','Bravo','pm','Bravo','inbox',2,'2026-12-27');
         INSERT INTO milestones (position,title,proof,due) VALUES (0,'One','Ann does it','2027-01-04'), (1,'Two','Bob does it','2027-01-17');
         INSERT INTO roadmap_items (id,idea_id,title,position,created_at,milestone,pinned,story) VALUES
           ('rmp_a','ide_a','Alpha',2,'2026-12-27',0,1,'As Ann'), ('rmp_b','ide_b','Bravo',1,'2026-12-27',1,0,'');
         INSERT INTO roadmap_items (id,kind,title,note,position,created_at,milestone) VALUES ('rmp_c','founder','Call Ann','Ask',3,'2026-12-27',0);",
    )
    .unwrap();
    let dump = |db: &rusqlite::Connection, sql: &str| -> Vec<Vec<rusqlite::types::Value>> {
        let mut statement = db.prepare(sql).unwrap();
        let width = statement.column_count();
        statement.query_map([], |r| (0..width).map(|c| r.get(c)).collect()).unwrap().map(Result::unwrap).collect()
    };
    let (milestones, items) = ("SELECT position,title,proof FROM milestones ORDER BY position", "SELECT * FROM roadmap_items ORDER BY id");
    let before = (dump(&old, milestones), dump(&old, items));
    drop(old);

    let board = serde_json::to_value(b.store.board(&product).unwrap()).unwrap();
    assert_eq!(board, json!({"headline": "Prove it", "reviewedAt": "2026-12-28", "milestones": [
        {"position": 0, "title": "One", "proof": "Ann does it"}, {"position": 1, "title": "Two", "proof": "Bob does it"}
    ]}));
    assert_eq!((listed(&b, &product, Some(0)), listed(&b, &product, Some(1))), (vec!["Alpha".into(), "Call Ann".into()], vec!["Bravo".to_string()]));
    let now = rusqlite::Connection::open(&path).unwrap();
    let mut kept = dump(&now, items);
    // Columns added since then come last.
    kept.iter_mut().for_each(|row| row.truncate(before.1[0].len()));
    assert_eq!((dump(&now, milestones), kept), before);
    assert_eq!(dump(&now, "SELECT name FROM pragma_table_info('milestones')").len(), 3, "the date is gone");
}

/// Titles in one milestone as Plan lists them, or in Not now.
fn listed(b: &Bench, product: &str, milestone: Option<i64>) -> Vec<String> {
    b.store.roadmap(product).unwrap().into_iter().filter(|i| i.milestone == milestone).map(|i| i.title).collect()
}

/// Scripts one draft, with the title an edited prompt may still ask for.
fn draft(b: &Bench, prompt: &str) {
    let answer = json!({"title": "A name of its own", "story": "I want it", "builds": ["It"], "workedIf": "w", "stopIf": "s", "files": [], "risk": "r", "frames": [], "prompt": prompt});
    b.agent.then(move |job| {
        assert!(!job.schema["required"].to_string().contains("title"));
        answer
    });
}

#[tokio::test]
async fn an_item_goes_by_its_ideas_name() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let other = b.store.create_product("Roughly This again", "").unwrap().id;
    b.store.add_idea(&product, "Alpha").unwrap();
    b.store.add_idea(&product, "Bravo").unwrap();
    review(&b, &product, &[&["Alpha"], &["Bravo"]], &["Call Ann"]).await;
    let find = |title: &str| b.store.roadmap(&product).unwrap().into_iter().find(|i| i.title == title).unwrap();
    let alpha = find("Alpha").id;
    let item = || b.store.roadmap_item(&product, &alpha).unwrap();

    // Drafting and redrafting change the plan, never the name.
    for prompt in ["First", "Second"] {
        draft(&b, prompt);
        b.pm().plan(&product, &alpha).await.unwrap();
        assert_eq!((item().title.as_str(), item().handoff.unwrap().prompt.as_str()), ("Alpha", prompt));
    }

    // One drafted under another name, as earlier versions left it, needs nothing done to it.
    let db = rusqlite::Connection::open(b.data.join("products").join(&product).join("product.db")).unwrap();
    db.execute("UPDATE roadmap_items SET title='A name of its own' WHERE id=?1", [&alpha]).unwrap();
    assert_eq!(item().title, "Alpha");

    // A failed draft leaves the last good plan and the name.
    b.agent.then(|_| json!({}));
    b.agent.then(|_| json!({}));
    assert!(b.pm().plan(&product, &alpha).await.is_err());
    assert_eq!((item().title.as_str(), item().handoff.unwrap().prompt.as_str()), ("Alpha", "Second"));

    // A review renames the idea. Its drafted, placed item follows, and nothing else moves.
    b.store.place(&product, &alpha, Some(1), None).unwrap();
    let (was, elsewhere) = (item(), json!([b.store.ideas(&other).unwrap(), b.store.roadmap(&other).unwrap()]));
    let renamed = |title: &str, take: &str| {
        let ideas: Vec<Value> = b.store.ideas(&product).unwrap().iter().map(|i| {
            json!({"id": i.id, "title": if i.item_id.as_ref() == Some(&alpha) { title } else { &i.title }, "take": take,
                "reasons": [{"basis": "guess", "text": "It helps"}], "against": "It takes time", "size": "quick", "recordIds": []})
        }).collect();
        json!({"headline": "Prove it", "ideas": ideas, "milestones": [
            {"title": "One", "proof": "p", "ideaIds": [], "founderTasks": [{"title": "Call Ann", "note": "Ask"}]}, {"title": "Two", "proof": "p", "ideaIds": [], "founderTasks": []}]})
    };
    let answer = renamed("Alpha, clearer", "Yes.");
    b.agent.then(|_| answer);
    b.pm().review(&product, "").await.unwrap();
    let mut expected = json!(was);
    expected["title"] = json!("Alpha, clearer");
    assert_eq!(json!(item()), expected);
    assert!(b.store.ideas(&product).unwrap().iter().any(|i| i.title == "Alpha, clearer" && i.original == "Alpha"));
    assert_eq!(find("Call Ann").kind, "founder");
    assert_eq!(json!([b.store.ideas(&other).unwrap(), b.store.roadmap(&other).unwrap()]), elsewhere);

    // A refused review changes no name.
    for _ in 0..2 {
        let refused = renamed("Refused", "");
        b.agent.then(|_| refused);
    }
    assert!(b.pm().review(&product, "").await.is_err());
    assert_eq!(json!(item()), expected);

    // Without an idea, or as one of several for it, an item keeps its own title.
    db.execute_batch(
        "INSERT INTO roadmap_items (id,title,position,created_at) VALUES ('rmp_none','On its own',90,'2026-12-27');
         INSERT INTO roadmap_items (id,idea_id,title,position,created_at,built_at) SELECT 'rmp_two',idea_id,'Second half',91,'2026-12-27','2026-12-28' FROM roadmap_items WHERE title='A name of its own';",
    )
    .unwrap();
    for title in ["On its own", "Second half", "A name of its own", "Bravo", "Call Ann"] {
        find(title);
    }
}

#[tokio::test]
async fn several_items_are_sent_together_or_not_at_all() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    for title in ["Alpha", "Bravo", "Charlie"] {
        b.store.add_idea(&product, title).unwrap();
    }
    review(&b, &product, &[&["Bravo"], &["Alpha"]], &[]).await;
    let charlie = b.store.ideas(&product).unwrap().into_iter().find(|i| i.title == "Charlie").unwrap().id;
    b.store.place(&product, &charlie, None, None).unwrap();
    // The plan's order, and not the order they are picked in: Not now comes last.
    let order = ["Bravo", "Alpha", "Charlie"];
    let find = |title: &str| b.store.roadmap(&product).unwrap().into_iter().find(|i| i.title == title).unwrap();
    for title in order {
        draft(&b, &format!("Build {title}"));
        b.pm().plan(&product, &find(title).id).await.unwrap();
    }
    let picked = || ["Charlie", "Alpha", "Bravo"].map(|title| {
        let i = find(title);
        let handoff = i.handoff.unwrap();
        Sending { id: i.id, handoff: handoff.id, prompt: handoff.prompt, pictures: vec![] }
    });
    let root = b.repo.join(".roughlythis");
    let names = |dir: &Path| -> BTreeSet<String> {
        std::fs::read_dir(dir).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    };
    let sent = || b.store.sent(&product).unwrap().into_iter().map(|s| s.folder).collect::<BTreeSet<_>>();

    // Nowhere to send it, and then two places.
    assert!(inbox::send(&b.store, &product, &picked()).unwrap_err().to_string().contains("no folder"));
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();
    let second = b.repo.with_file_name("second");
    std::fs::create_dir(&second).unwrap();
    b.store.add_source(&product, "folder", &second.to_string_lossy(), None).unwrap();
    assert!(inbox::send(&b.store, &product, &picked()).unwrap_err().to_string().contains("Choose the folder"));
    assert!(!root.exists() && sent().is_empty());
    inbox::use_as_main(&b.store, &product, &source).unwrap();

    inbox::send(&b.store, &product, &picked()).unwrap();
    let first = names(&root.join("inbox"));
    assert_eq!((first.len(), sent()), (3, first.clone()));
    assert_eq!(names(&second), BTreeSet::new());
    let brief = |name: &String| std::fs::read_to_string(root.join("inbox").join(name).join("brief.md")).unwrap();
    let listed: Vec<&String> = order.iter().map(|t| first.iter().find(|n| n.starts_with(&t.to_lowercase())).unwrap()).collect();
    let in_order = format!("batch_order:\n{}---\n", listed.iter().map(|n| format!("  - {n}\n")).collect::<String>());
    let batch = |name: &String| brief(name).lines().find(|l| l.starts_with("batch: ")).unwrap().to_string();
    for (n, name) in listed.iter().enumerate() {
        let text = brief(name);
        assert!(text.contains(&in_order) && text.contains(&format!("\nplace: {} of 3\n", n + 1)) && text.contains(&format!("Build {}", order[n])), "{text}");
        assert_eq!(batch(name), batch(listed[0]));
    }

    // Each refusal leaves the inbox, the records and the earlier copies as they were.
    let unchanged = |why: &str| {
        assert_eq!((names(&root.join("inbox")), sent()), (first.clone(), first.clone()), "{why}");
        assert!(first.iter().all(|n| !root.join("inbox").join(n).join("claim").exists()), "{why}");
        assert!(names(&root).iter().all(|n| !n.starts_with(".new-") && !n.starts_with(".old-")), "{why}");
    };
    let mut stale = picked();
    stale[2].handoff = "hof_gone".into();
    assert!(inbox::send(&b.store, &product, &stale).unwrap_err().to_string().contains("\"Bravo\" changed"));
    unchanged("a changed plan");

    let other = b.store.create_product("Roughly This again", "").unwrap().id;
    assert!(inbox::send(&b.store, &other, &picked()).is_err());
    unchanged("another product's items");

    let path = b.data.join("products").join(&product).join("product.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(&format!(
        "CREATE TRIGGER stop BEFORE UPDATE OF folder ON handoffs WHEN NEW.roadmap_id='{}' BEGIN SELECT RAISE(ABORT,'full'); END;",
        find("Charlie").id
    ))
    .unwrap();
    assert!(inbox::send(&b.store, &product, &picked()).is_err());
    db.execute_batch("DROP TRIGGER stop").unwrap();
    unchanged("the last record cannot be written");

    let work = |name: &str, file: &str| (name.to_string(), vec![(file.to_string(), b"x".to_vec())]);
    assert!(inbox::leave(&b.repo, &[work("one", "brief.md"), work("two", "brief.md"), work("three", "a\0b")]).is_err());
    unchanged("the last folder cannot be written");
    // Its place is taken, so the first two are already in when the last is refused.
    let taken = root.join("inbox/three");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("brief.md"), "someone else's").unwrap();
    assert!(inbox::leave(&b.repo, &[work("one", "brief.md"), work("two", "brief.md"), work("three", "brief.md")]).is_err());
    assert!(!root.join("inbox/one").exists() && !root.join("inbox/two").exists());
    std::fs::remove_dir_all(taken).unwrap();
    unchanged("the last folder cannot be moved in");

    // Sent again with one of them taken: that one stays, and the others are replaced.
    std::fs::create_dir(root.join("inbox").join(listed[0]).join("claim")).unwrap();
    std::fs::rename(root.join("inbox").join(listed[0]), root.join("active").join(listed[0])).unwrap();
    inbox::send(&b.store, &product, &picked()).unwrap();
    let again = names(&root.join("inbox"));
    assert!(again.len() == 3 && again.is_disjoint(&first));
    assert_eq!((names(&root.join("active")), sent()), (BTreeSet::from([listed[0].clone()]), again));

    // One alone says nothing about a batch.
    let [_, _, bravo] = picked();
    inbox::send(&b.store, &product, &[bravo]).unwrap();
    let alone = b.store.sent(&product).unwrap().into_iter().find(|s| s.item == find("Bravo").id).unwrap().folder;
    assert!(!brief(&alone).contains("batch"));
}

#[tokio::test]
async fn the_founders_order_survives_a_review() {
    let mut b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    for title in ["Alpha", "Bravo", "Charlie", "Delta", "Echo"] {
        b.store.add_idea(&product, title).unwrap();
    }
    let item = |b: &Bench, title: &str| b.store.roadmap(&product).unwrap().into_iter().find(|i| i.title == title).unwrap().id;
    let place = |b: &Bench, title: &str, milestone: i64, before: Option<&str>| {
        b.store.place(&product, &item(b, title), Some(milestone), before.map(|t| item(b, t)).as_deref()).unwrap()
    };
    review(&b, &product, &[&["Alpha", "Bravo", "Charlie"], &["Delta", "Echo"]], &[]).await;
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Bravo", "Charlie"]);

    // First of what is left to build, below something built. The PM wants it second.
    b.store.set_built(&product, &item(&b, "Alpha"), true).unwrap();
    place(&b, "Charlie", 0, Some("Bravo"));
    review(&b, &product, &[&["Bravo", "Charlie", "Fresh"], &["Delta", "Echo"]], &[]).await;
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Charlie", "Bravo", "Fresh"], "placed first stays first");

    // Two placed items keep their order, and the PM's order fills in after them.
    place(&b, "Echo", 0, Some("Bravo"));
    review(&b, &product, &[&["Newer", "Fresh", "Bravo"], &["Delta"]], &["Call Ann"]).await;
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Charlie", "Echo", "Newer", "Fresh", "Bravo", "Call Ann"]);

    // Something built keeps as many ideas ahead of it as it had.
    b.store.set_built(&product, &item(&b, "Newer"), true).unwrap();
    // Placed after more ideas than the next plan has: last, still behind the others.
    place(&b, "Bravo", 0, None);
    review(&b, &product, &[&[], &["Delta", "Fresh"]], &["Call Ann"]).await;
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Charlie", "Echo", "Newer", "Call Ann", "Bravo"]);

    // A placed idea that is set aside does not count, and comes back where it was.
    let charlie = b.store.ideas(&product).unwrap().into_iter().find(|i| i.title == "Charlie").unwrap().id;
    b.store.set_idea_open(&product, &charlie, false).unwrap();
    review(&b, &product, &[&["Later"], &["Fresh", "Delta"]], &[]).await;
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Echo", "Newer", "Bravo", "Later"]);
    b.store.set_idea_open(&product, &charlie, true).unwrap();
    assert_eq!(listed(&b, &product, Some(0)), ["Alpha", "Charlie", "Echo", "Newer", "Bravo", "Later"]);

    // The second milestone goes away: what was placed in it follows everything here.
    place(&b, "Delta", 1, Some("Fresh"));
    review(&b, &product, &[&["Fresh", "Later"]], &[]).await;
    let last = ["Alpha", "Charlie", "Echo", "Newer", "Bravo", "Fresh", "Later", "Delta"];
    assert_eq!(listed(&b, &product, Some(0)), last);
    b.reopen();
    assert_eq!(listed(&b, &product, Some(0)), last);
    assert!(b.store.place(&product, &item(&b, "Delta"), Some(1), None).is_err(), "that milestone is gone");
    assert_eq!(listed(&b, &product, Some(0)), last, "a refused move changes nothing");
}

#[tokio::test]
async fn undo_steps_back_one_correction() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();
    b.agent.then(|_| first_scan());
    b.pm().scan(&product, &source).await.unwrap();
    let id = b.store.knowledge(&product).unwrap().features[0].id.clone();
    let audience = || b.store.knowledge(&product).unwrap().features[0].audience.clone();
    let one = b.store.correct(&product, &id, "audience", "One", "").unwrap();
    let two = b.store.correct(&product, &id, "audience", "Two", "").unwrap();
    b.store.undo_correction(&product, &two.id).unwrap();
    assert_eq!(audience(), "One");
    b.store.undo_correction(&product, &one.id).unwrap();
    assert_eq!(audience(), "Beginners");
    assert!(b.store.correct(&product, &id, "behaviour", "Anything", "").is_err());
}

#[tokio::test]
async fn a_comment_puts_finished_work_back() {
    let b = Bench::new();
    let product = b.store.create_product("Roughly This", "").unwrap().id;
    let other = b.store.create_product("Roughly This again", "").unwrap().id;
    let hub = b.data.with_file_name("hub").join("sample/app.git");
    std::fs::create_dir_all(&hub).unwrap();
    git(&hub, &["init", "-q", "--bare"]);
    git(&hub, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&b.repo, &["push", "-q", &hub.to_string_lossy(), "HEAD:refs/heads/main"]);
    let head = Command::new("git").arg("-C").arg(&b.repo).args(["rev-parse", "HEAD"]).output().unwrap().stdout;
    let head = String::from_utf8(head).unwrap().trim().to_string();
    b.store.add_source(&product, "git", &b.repo.to_string_lossy(), Some("sample/app")).unwrap();

    let idea = b.store.add_idea(&product, "Send several").unwrap();
    let finished = json!({"ideas": [{"id": idea, "parts": [{"asked": "Send them", "done": true, "commits": [head]}], "why": "Plan can send several."}]});
    let again = finished.clone();
    b.agent.then(|_| finished);
    assert_eq!(b.pm().check_done(&product).await.unwrap(), ["Send several"]);
    let item = || b.store.roadmap(&product).unwrap().remove(0);
    let id = item().id;
    let target = Target { id: id.clone(), label: "Plan / Send several".into(), focus: None };
    let offered = |job: &Job| job.schema["properties"].get("notFinished").is_some();
    let last = || b.store.messages(&product, &id).unwrap().pop().unwrap();
    let was = item().built_at;
    assert!(was.is_some());

    // A question leaves it finished.
    b.agent.then(move |job| {
        assert!(offered(job));
        json!({"reply": "It is on Plan.", "reassess": false, "frames": [], "prompt": null, "notFinished": false})
    });
    assert!(!b.pm().chat(&product, &target, "Where do I find it?").await.unwrap());
    assert_eq!((item().built_at, last().change), (was.clone(), None));

    // So do an answer that never comes and one whose drawing is refused. What was said is kept.
    b.agent.then(|_| json!({"notFinished": true}));
    assert!(b.pm().chat(&product, &target, "It loses my order.").await.is_err());
    b.agent.then(|_| {
        json!({"reply": "Put back.", "reassess": false, "prompt": null, "notFinished": true, "frames": [{"key": "plan", "name": "Plan", "kind": "proposed", "goal": "g",
            "menu": [], "active": null, "assumptions": [], "elements": [{"kind": "button", "label": "Send", "primary": true, "target": "nowhere"}]}]})
    });
    assert!(b.pm().chat(&product, &target, "It still loses my order.").await.is_err());
    assert_eq!((item().built_at, last().role.as_str(), last().content.as_str()), (was, "user", "It still loses my order."));

    // Another product cannot reach it: an unscripted model call would panic.
    assert!(b.pm().chat(&other, &target, "It is not done.").await.is_err());
    assert!(item().built_at.is_some());

    // Saying it is unfinished puts it back and asks for a review.
    let unfinished = json!({"reply": "You are right. I put it back.", "reassess": false, "frames": [], "prompt": null, "notFinished": true});
    let same = unfinished.clone();
    b.agent.then(|_| unfinished);
    assert!(b.pm().chat(&product, &target, "It does not keep my order.").await.unwrap());
    assert_eq!((item().built_at, last().change), (None, Some(json!([{"type": "reopened"}]))));
    assert!(!b.store.ideas(&product).unwrap()[0].built);

    // The same answer about something that is not finished is refused.
    let refused = item().not_built_at;
    b.agent.then(move |job| {
        assert!(!offered(job));
        same
    });
    assert!(b.pm().chat(&product, &target, "It does not keep my order.").await.is_err());
    assert_eq!((item().built_at, item().not_built_at, last().role.as_str()), (None, refused.clone(), "user"));

    // And if it stopped being finished while the PM was thinking, there is nothing to put back.
    let file = b.data.join("products").join(&product).join("product.db");
    let open = move || rusqlite::Connection::open(&file).unwrap();
    let db = open();
    db.execute("UPDATE roadmap_items SET built_at='2027-01-01T00:00:00.000Z'", []).unwrap();
    b.agent.then(move |_| {
        open().execute("UPDATE roadmap_items SET built_at=NULL", []).unwrap();
        json!({"reply": "Put back.", "reassess": false, "frames": [], "prompt": null, "notFinished": true})
    });
    assert!(!b.pm().chat(&product, &target, "It is not done.").await.unwrap());
    assert_eq!((item().not_built_at, last().change), (refused, None));

    // The same commits, read again as if for the first time, do not finish it.
    db.execute("UPDATE sources SET checked_commit=NULL", []).unwrap();
    b.agent.then(|_| again);
    assert!(b.pm().check_done(&product).await.unwrap().is_empty());
    assert_eq!((item().built_at, b.agent.pending()), (None, 0));
}
