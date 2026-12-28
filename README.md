# Roughly This

A local desktop product manager for founders who already use a coding agent. Describe a problem in plain English. It reads your product, investigates, recommends what to do and sketches how the experience would change. You decide what goes on the roadmap, and the last button is **Copy prompt**.

There are no Roughly This servers. Your data stays in SQLite on your computer. The thinking is done by your own Claude Code, which sends the material for each request to Anthropic.

## Status

Early. The first complete flow works on Windows: create a product, scan a local folder, approve strategy, correct what the scan got wrong, investigate an idea, see the evidence behind the advice, question or overrule it, plan it, copy a prompt, and rescan after the code changes.

Not built yet: Dashboard, Research and document intake, the Architecture tab, automatic refresh, PM-initiated reviews, PM ranking, drag and drop, fresh conversations, comparing returned work with the plan, removing a source, and a tested installer.

Known limit: ideas investigated at the same moment cannot see each other's advice, so they can still recommend the same work. Ideas investigated later can.

## Run it

You need [Claude Code](https://code.claude.com) signed in, Git, Node 24 and Rust (stable). On Windows you also need the Visual Studio C++ build tools and WebView2.

```sh
npm install
npm run tauri dev
```

If the repository is in a synced folder such as OneDrive, move the build output somewhere else first. Create `.cargo/config.toml` (ignored by Git):

```toml
[build]
target-dir = "C:/cargo-target/roughlythis"
```

Set `ROUGHLY_THIS_DATA_DIR` to try things out without touching your real data.

## Check it

```sh
npm run build
cd src-tauri
cargo test
cargo clippy --all-targets
```

The tests run the whole flow against real SQLite, files and Git, with scripted agent answers. They never call Claude.

## Walk through Cedar DNS

1. Copy `fixtures/cedar-dns` somewhere outside this repository and run `git init` there, then commit it.
2. Create a product named Cedar DNS, add that folder and start the scan.
3. In Strategy, choose **Suggest priorities** and approve one.
4. In Product > User Interface, select the DNS records screen and tell the PM what it got wrong. Restart the app: the correction is still there.
5. In Ideas, enter "Customers keep asking where to change an MX record." and choose **Investigate**. Add a few more if you like: three run at once and the rest wait.
6. Open the idea to see what the PM found and which options it passed over. Choose **Ask** on anything you doubt, or **Overrule** a call you disagree with.
7. Choose **Add to Roadmap**, select a frame, ask for a change, then **Copy prompt**.
8. Copy `fixtures/cedar-dns-linked/DomainDetail.tsx` over `src/pages/DomainDetail.tsx` in your copy and choose **Refresh** in Sources. The journey updates, and the idea and plan ask for another look.

## Folders and GitHub

Add a folder, a GitHub repository, or both. A checkout and its repository become one source whichever you add first. Sources shows how the two differ: commits only on one side, the files they touch and uncommitted work. The PM reads one copy, the folder unless you choose GitHub, and each investigation records which copy and commit it read.

GitHub is read with the login your GitHub CLI already has. Public repositories work without one. Your checkout is never fetched into, pulled or changed: comparisons happen in a cache in the app's own data folder.

Untick folders that are not your product, such as samples or test data. For this repository, that is `fixtures`.

## How it is put together

| Path | Responsibility |
| --- | --- |
| `src/` | React interface |
| `src-tauri/src/store/` | The only code that writes. One database per product. Observations, corrections and strategy are stored separately. |
| `src-tauri/src/repos.rs` | Decides which copy of a source is read, and compares a folder with GitHub |
| `src-tauri/src/scan.rs` | Finds permitted files, detects changes and stages a temporary copy for Claude to read |
| `src-tauri/src/agent.rs` | The only code that knows about the Claude Code CLI |
| `src-tauri/src/pm.rs` | Gathers context, asks for a structured answer and validates it |
| `prompts/` | The PM's default instructions, editable in Settings |

Claude never reads your checkout directly. It gets a temporary copy without ignored files, hidden files, dependencies, build output or files that look like credentials. It runs without a shell, edit tools, your plugins or your MCP servers. Investigations may search the web.
