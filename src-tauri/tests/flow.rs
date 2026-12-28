//! The Cedar DNS flow end to end: real SQLite, real files, real git, scripted
//! agent answers. Nothing outside the test's own temp directory is touched.

use roughly_this_lib::agent::{Agent, Job, Pending, Progress};
use roughly_this_lib::error::Error;
use roughly_this_lib::pm::{Focus, Pm, ScanOutcome, Target};
use roughly_this_lib::repos::{self, Repos};
use roughly_this_lib::store::{PriorityDraft, Store};
use serde_json::{Value, json};
use std::collections::VecDeque;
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

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() { copy(&entry.path(), &target) } else { std::fs::copy(entry.path(), target).map(|_| ()).unwrap() }
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures")
}

fn git(repo: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false"];
    let done = Command::new("git").arg("-C").arg(repo).args(identity).args(args).output().unwrap();
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (data, repo) = (dir.path().join("data"), dir.path().join("cedar"));
        copy(&fixtures().join("cedar-dns"), &repo);
        std::fs::write(repo.join(".env"), "REGISTRAR_TOKEN=do-not-read").unwrap();
        std::fs::write(repo.join("credentials.json"), "{\"token\":\"do-not-read\"}").unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "Cedar DNS"]);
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
    json!({"id": id, "name": "Update mail routing", "actor": "Owner", "goal": "Point mail at a new provider", "trigger": "Provider gives an MX value",
           "success": "Record saved", "recovery": "Draft is kept", "steps": steps, "refs": refs("src/pages/DnsEditor.tsx")})
}

fn first_scan() -> Value {
    json!({
        "overview": "A registrar dashboard for managing domains.",
        "features": [
            {"id": "new_dns", "parentId": null, "name": "Edit DNS records", "purpose": "Change where a domain points", "behaviour": "Edits A, AAAA, CNAME, MX and TXT",
             "audience": "Beginners", "availability": "Owners", "refs": refs("src/pages/DnsEditor.tsx")},
            {"id": "new_mx", "parentId": "new_dns", "name": "Edit MX", "purpose": "Route mail", "behaviour": "MX value and priority",
             "audience": "Beginners", "availability": "Owners", "refs": refs("src/pages/DnsEditor.tsx")}
        ],
        "screens": [
            screen("new_detail", "Domain details", "/domains/:domain", "Domains list", "src/pages/DomainDetail.tsx", json!([]),
                   json!([{"kind": "link", "label": "Renewal settings", "detail": "", "required": false}])),
            screen("new_editor", "DNS records", "/domains/:domain/dns", "Advanced settings > Zone files only", "src/pages/DnsEditor.tsx", json!(["new_dns", "new_mx"]),
                   json!([{"kind": "field", "label": "Value", "detail": "", "required": true}]))
        ],
        "journeys": [journey("new_mail", json!([{"screenId": "new_editor", "action": "Open Advanced settings, then the zone", "result": "Records listed"}]))],
        "retired": [], "conflicts": [], "changes": [], "gaps": []
    })
}

fn frame(key: &str, label: &str, target: Value) -> Value {
    json!({"key": key, "name": label, "kind": "proposed", "goal": "Reach the editor", "assumptions": [],
           "elements": [{"kind": "heading", "text": label}, {"kind": "button", "label": "Manage DNS records", "primary": true, "target": target}]})
}

fn target(id: &str, frame_key: Option<&str>) -> Target {
    let focus = frame_key.map(|key| Focus { kind: "frame".into(), key: key.into() });
    Target { id: id.into(), label: "Selected".into(), focus }
}

fn recommend(title: &str, call: &str, priority: Value, records: Value) -> Value {
    json!({"title": title, "call": call, "summary": "s", "rationale": "r", "ux": "u", "objection": "o", "displaces": "d",
           "priorityId": priority, "reconsider": "c", "recordIds": records})
}

fn investigated(problem: &str, options: Value, recommendations: Value) -> Value {
    json!({"title": "t", "problem": problem, "affected": "a", "existing": "e", "verdict": "v", "confidence": "medium", "confidenceReason": "c",
           "findings": [], "assumptions": [], "options": options, "questions": [], "recommendations": recommendations})
}

fn priority() -> PriorityDraft {
    serde_json::from_value(json!({"title": "Make routine DNS changes easy to find", "beneficiary": "Owners", "test": "Found without support", "tradeoff": "Expert tools come second"})).unwrap()
}

#[tokio::test]
async fn cedar_dns_flow() {
    let mut b = Bench::new();
    let product = b.store.create_product("Cedar DNS", "Domains without an IT department").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();

    // 1. Scan. The agent is given a copy without credentials.
    b.agent.then(|job| {
        let dir = job.read_dir.as_ref().unwrap();
        assert!(dir.join("src/pages/DnsEditor.tsx").exists());
        assert!(!dir.join(".env").exists() && !dir.join("credentials.json").exists() && !dir.join(".git").exists());
        assert!(!job.prompt.contains("do-not-read"));
        first_scan()
    });
    assert!(matches!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Updated { .. }));

    // 2. Strategy: proposed by the PM, approved only by the founder.
    b.agent.then(|job| {
        assert!(job.read_dir.as_ref().unwrap().join("source-1/docs").exists(), "documents reach the strategy");
        json!({"priorities": [{"title": "Make routine DNS changes easy to find", "beneficiary": "Owners", "test": "t", "tradeoff": "x", "rationale": "r"}]})
    });
    b.pm().propose_strategy(&product).await.unwrap();
    let proposed = b.store.strategy(&product).unwrap().priorities.remove(0);
    assert_eq!(proposed.status, "proposed");
    b.store.decide_priority(&product, &proposed.id, proposed.revision, true, None).unwrap();

    // 3. A correction in chat lands on the selected record and survives a restart.
    let editor = b.store.knowledge(&product).unwrap().screens.into_iter().find(|s| s.name == "DNS records").unwrap();
    b.agent.then(|_| json!({"reply": "Changed.", "corrections": [{"field": "audience", "value": "Owners who know what an MX record is"}]}));
    b.pm().chat(&product, &target(&editor.id, None), "They know what an MX record is").await.unwrap();
    b.reopen();
    let find = |b: &Bench| b.store.knowledge(&product).unwrap().screens.into_iter().find(|s| s.id == editor.id).unwrap();
    assert_eq!(find(&b).audience, "Owners who know what an MX record is");

    // 4. Idea: saved verbatim, investigated against the existing editor.
    let words = "Customers keep asking where to change an MX record.";
    let idea = b.store.add_idea(&product, words, "founder").unwrap();
    let (cited, approved) = (editor.id.clone(), proposed.id.clone());
    b.agent.then(move |job| {
        assert!(job.prompt.contains("Owners who know what an MX record is"), "corrections reach the investigation");
        assert!(job.read_dir.as_ref().unwrap().join("source-1/src/App.tsx").exists());
        let rec = |title: &str| recommend(title, "pursue", json!(approved), json!([cited]));
        investigated("The editor exists but is buried", json!([]), json!([rec("Link the editor from domain details"), rec("Rename Zone files")]))
    });
    b.pm().investigate(&product, &idea, "").await.unwrap();
    let found = b.store.idea(&product, &idea).unwrap();
    assert_eq!((found.original.as_str(), found.status.as_str(), found.recommendations.len()), (words, "recommended", 2));

    // 5. Roadmap: accept one, keep the other, revise one frame, get a fresh prompt.
    let item = b.store.add_to_roadmap(&product, &found.recommendations[0].id).unwrap();
    assert_eq!(b.store.add_to_roadmap(&product, &found.recommendations[0].id).unwrap(), item, "accepting twice is harmless");
    assert_eq!(b.store.idea(&product, &idea).unwrap().recommendations[1].status, "open");
    b.agent.then(|_| {
        json!({"title": "Link the editor", "outcome": "o", "scope": "s", "exclusions": "e", "risks": "r", "successCheck": "c",
               "stories": [{"story": "When...", "failurePath": "Draft kept"}],
               "frames": [frame("details", "Domain details", json!("records")), frame("records", "DNS records", Value::Null)], "prompt": "First prompt"})
    });
    b.pm().plan(&product, &item).await.unwrap();
    let before = b.store.roadmap_item(&product, &item).unwrap();
    b.agent.then(|_| json!({"reply": "Moved.", "frames": [frame("details", "Domain details, link on top", json!("records"))], "prompt": "Second prompt"}));
    b.pm().chat(&product, &target(&item, Some("details")), "Put it at the top").await.unwrap();
    let after = b.store.roadmap_item(&product, &item).unwrap();
    assert_ne!(before.frames[0], after.frames[0]);
    assert_eq!(before.frames[1], after.frames[1], "unselected frame untouched");
    let handoff = after.handoff.unwrap();
    assert_eq!((handoff.prompt.as_str(), handoff.stale), ("Second prompt", false));
    b.store.mark_copied(&product, &handoff.id, "Second prompt").unwrap();
    assert_eq!(b.store.roadmap_item(&product, &item).unwrap().handoff.unwrap().id, handoff.id);
    b.store.mark_copied(&product, &handoff.id, "Edited, then copied").unwrap();
    let copied = b.store.roadmap_item(&product, &item).unwrap().handoff.unwrap();
    assert_eq!((copied.prompt.as_str(), copied.stale, copied.copied_at.is_some()), ("Edited, then copied", false, true), "what was copied is what is kept and shown");

    // 6a. Nothing changed: no model call (the script queue is empty) and no new records.
    assert_eq!(b.agent.pending(), 0);
    assert_eq!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Unchanged);

    // 6b. The editor is now linked from domain details.
    std::fs::copy(fixtures().join("cedar-dns-linked/DomainDetail.tsx"), b.repo.join("src/pages/DomainDetail.tsx")).unwrap();
    let mail = b.store.knowledge(&product).unwrap().journeys.remove(0);
    let (editor_id, mail_id) = (editor.id.clone(), mail.id.clone());
    b.agent.then(move |job| {
        assert!(job.prompt.contains("\"changed\": [\n    \"src/pages/DomainDetail.tsx\"\n  ]"));
        let mut p = nothing();
        p["screens"] = json!([screen(&editor_id, "DNS records", "/domains/:domain/dns", "Domain details, or Advanced settings", "src/pages/DnsEditor.tsx", json!([]), json!([]))]);
        p["journeys"] = json!([journey(&mail_id, json!([{"screenId": editor_id, "action": "Choose Manage DNS records on domain details", "result": "Records listed"}]))]);
        // The model wrongly offers an existing feature as new: must not duplicate.
        p["features"] = json!([{"id": "new_again", "parentId": null, "name": "Edit DNS records", "purpose": "Change where a domain points",
            "behaviour": "Edits records", "audience": "Beginners", "availability": "Owners", "refs": refs("src/pages/DnsEditor.tsx")}]);
        p["changes"] = json!(["DNS records can now be opened from domain details."]);
        p
    });
    b.pm().scan(&product, &source).await.unwrap();
    let known = b.store.knowledge(&product).unwrap();
    assert_eq!((known.features.len(), known.screens.len(), known.journeys.len()), (2, 2, 1), "no duplicates");
    assert_eq!(known.journeys[0].id, mail.id);
    assert!(known.journeys[0].steps[0].action.contains("Manage DNS records"));
    assert_eq!(find(&b).audience, "Owners who know what an MX record is", "correction outlives the rescan");
    assert_eq!(b.store.strategy(&product).unwrap().priorities[0].status, "approved");
    let idea = b.store.idea(&product, &idea).unwrap();
    assert!(idea.needs_review.is_some() && idea.recommendations.iter().all(|r| r.needs_review.is_some()));
    let item = b.store.roadmap_item(&product, &item).unwrap();
    assert!(item.needs_review.is_some() && item.handoff.as_ref().unwrap().stale);
    assert_eq!(item.lane, "next", "a code change is not proof that it shipped");

    // 9. The folder and its GitHub repository are one source, whichever came first.
    let here = b.repo.to_string_lossy().to_string();
    let hub = b.repo.with_file_name("hub").join("cedar/dns.git");
    std::fs::create_dir_all(&hub).unwrap();
    git(&hub, &["init", "-q", "--bare"]);
    git(&b.repo, &["add", "."]);
    git(&b.repo, &["commit", "-q", "--allow-empty", "-m", "Release"]);
    git(&b.repo, &["push", "-q", &hub.to_string_lossy(), "HEAD"]);
    git(&b.repo, &["remote", "add", "origin", "git@github.com:Cedar/DNS.git"]);
    let linked = b.store.create_product("Linked", "").unwrap().id;
    let id = b.store.add_github_source(&linked, "cedar/dns").unwrap();
    assert_eq!(b.store.add_source(&linked, "git", &here, repos::detect(&b.repo).await.as_deref()).unwrap(), id);
    assert_eq!(b.store.add_github_source(&linked, "Cedar/dns").unwrap(), id);
    let choose = |reads: &str, skip: &[&str]| {
        b.store.set_source(&linked, &id, reads, None, &skip.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        b.store.source(&linked, &id).unwrap()
    };

    assert!(b.repos.missing("cedar/dns").await.is_none());
    assert!(b.repos.missing("cedar/typo").await.is_some(), "a wrong name never becomes a source");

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
    std::fs::write(other.join("docs/pricing.md"), "Now $29").unwrap();
    git(&other, &["commit", "-qam", "New price"]);
    git(&other, &["push", "-q", "origin", "HEAD"]);
    std::fs::write(b.repo.join("src/local.ts"), "export {}").unwrap();
    git(&b.repo, &["add", "src/local.ts"]);
    git(&b.repo, &["commit", "-qm", "Not pushed"]);
    std::fs::write(b.repo.join("src/draft.ts"), "export {}").unwrap();
    let link = b.repos.compare(&choose("local", &[]), true).await;
    assert_eq!((link.ahead, link.behind, link.problem), (1, 1, None));
    assert_eq!((link.incoming, link.outgoing, link.uncommitted), (vec!["docs/pricing.md".into()], vec!["src/local.ts".into()], vec!["src/draft.ts".to_string()]));

    // One copy is read, never a blend, and folders left out stay out.
    let github = b.repos.read(&choose("github", &["server"]), None).await.unwrap();
    assert_eq!(github.commit, link.github.map(|tip| tip.commit));
    assert!(!github.manifest.contains_key("src/local.ts") && github.manifest.contains_key("docs/pricing.md"));
    assert!(!github.manifest.keys().any(|path| path.starts_with("server/")));
}

#[tokio::test]
async fn bad_scans_leave_the_last_good_state() {
    let b = Bench::new();
    let product = b.store.create_product("Cedar DNS", "").unwrap().id;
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
    let product = b.store.create_product("Cedar DNS", "").unwrap().id;
    let source = b.store.add_source(&product, "git", &b.repo.to_string_lossy(), None).unwrap();
    b.agent.then(|_| first_scan());
    b.pm().scan(&product, &source).await.unwrap();
    let feature = b.store.knowledge(&product).unwrap().features[1].clone();
    b.store.correct(&product, &feature.id, "audience", "Administrators", "").unwrap();

    std::fs::rename(b.repo.join("src/pages/DnsEditor.tsx"), b.repo.join("src/pages/Records.tsx")).unwrap();
    b.agent.then(|_| nothing());
    assert_eq!(b.pm().scan(&product, &source).await.unwrap(), ScanOutcome::Updated { changes: vec![], affected: 0 });
    let now = b.store.knowledge(&product).unwrap().features[1].clone();
    assert_eq!((now.id, now.audience.as_str(), now.refs[0].path.as_str()), (feature.id, "Administrators", "src/pages/Records.tsx"));
}

#[tokio::test]
async fn late_answers_cannot_overwrite_newer_decisions() {
    let b = Bench::new();
    let product = b.store.create_product("Cedar DNS", "").unwrap().id;
    let other = b.store.create_product("Other", "").unwrap().id;
    let idea = b.store.add_idea(&product, "Something is slow", "founder").unwrap();
    let answer = || investigated("theirs", json!([]), json!([]));

    // The founder rewords the problem while the agent is working.
    let (data, p, i) = (b.data.clone(), product.clone(), idea.clone());
    b.agent.then(move |_| {
        let store = Store::new(data.join("../elsewhere")).unwrap(); // a second handle must not disturb the first
        assert!(store.products().unwrap().is_empty());
        let db = rusqlite::Connection::open(data.join("products").join(&p).join("product.db")).unwrap();
        db.execute("UPDATE ideas SET problem='mine', revision=revision+1 WHERE id=?1", [&i]).unwrap();
        answer()
    });
    assert!(b.pm().investigate(&product, &idea, "").await.is_err());
    assert_eq!(b.store.idea(&product, &idea).unwrap().problem, "mine");

    // A card dragged during the investigation stays where it was put.
    let (data, p, i) = (b.data.clone(), product.clone(), idea.clone());
    b.agent.then(move |_| {
        let db = rusqlite::Connection::open(data.join("products").join(&p).join("product.db")).unwrap();
        db.execute("UPDATE ideas SET status='parked' WHERE id=?1", [&i]).unwrap();
        answer()
    });
    b.pm().investigate(&product, &idea, "").await.unwrap();
    assert_eq!(b.store.idea(&product, &idea).unwrap().status, "parked");

    // The founder overrules one call and picks an option the PM passed over. A second
    // investigation replaces only what is undecided and cannot restate the rest.
    let option = json!([{"title": "Do it by hand", "description": "d", "gains": "g", "costs": "c", "chosen": false, "why": "w"}]);
    let recs = || json!([recommend("Measure first", "defer", Value::Null, json!([])), recommend("Undecided", "pursue", Value::Null, json!([]))]);
    b.agent.then(move |_| investigated("theirs", option, recs()));
    b.pm().investigate(&product, &idea, "").await.unwrap();
    let first = b.store.idea(&product, &idea).unwrap().recommendations;
    b.store.override_recommendation(&product, &first[0].id, Some("pursue"), "Customers are leaving").unwrap();
    let chosen = b.store.choose_option(&product, &idea, "Do it by hand", "").unwrap();
    b.agent.then(|job| {
        assert!(job.prompt.contains("Customers are leaving"), "the PM is told what was decided and why");
        investigated("theirs", json!([]), json!([recommend("measure FIRST", "decline", Value::Null, json!([])), recommend("New", "test", Value::Null, json!([]))]))
    });
    b.pm().investigate(&product, &idea, "Look again").await.unwrap();
    let after = b.store.idea(&product, &idea).unwrap().recommendations;
    let mut titles: Vec<_> = after.iter().map(|r| r.title.as_str()).collect();
    titles.sort();
    assert_eq!(titles, ["Do it by hand", "Measure first", "New"]);
    let kept = after.iter().find(|r| r.id == first[0].id).unwrap();
    assert_eq!((kept.call.as_str(), kept.founder_call.as_deref(), kept.founder_reason.as_str()), ("defer", Some("pursue"), "Customers are leaving"));
    assert!(after.iter().any(|r| r.id == chosen && r.origin == "founder"));
    let past = b.store.investigations(&product, &idea).unwrap();
    assert_eq!((past.len(), past[0].prompted_by.as_str()), (3, "Look again"), "earlier thinking is kept");

    // What was decided on one idea, and why, reaches the investigation of another.
    let second = b.store.add_idea(&product, "Something related", "founder").unwrap();
    b.agent.then(|job| {
        assert!(job.prompt.contains("Customers are leaving") && job.prompt.contains("Measure first"));
        investigated("related", json!([]), json!([]))
    });
    b.pm().investigate(&product, &second, "").await.unwrap();

    // Products never see each other's records, and undo restores the earlier wording.
    assert!(b.store.ideas(&other).unwrap().is_empty());
    assert!(b.store.idea(&other, &idea).is_err());
    b.store.add_priority(&product, &priority()).unwrap();
    assert!(b.store.strategy(&other).unwrap().priorities.is_empty());
}

#[tokio::test]
async fn undo_steps_back_one_correction() {
    let b = Bench::new();
    let product = b.store.create_product("Cedar DNS", "").unwrap().id;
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
