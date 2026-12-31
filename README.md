# Roughly This

A local desktop product manager for founders who already use a coding agent. Drop in half-formed ideas. It reads your product, ranks your ideas alongside its own, lays out a plan and sketches every screen that would change. You change what you disagree with, and the last button is **Copy prompt**.

There are no Roughly This servers. Your data stays in SQLite on your computer. The thinking is done by your own Claude Code, which sends the material for each request to Anthropic.

## Status

Early. The main flow works on Windows: create a product, scan a local folder, correct what the scan got wrong, add ideas, get them ranked and planned, move or refuse what you disagree with, see the storyboard for an item, copy its prompt, and rescan after the code changes.

Not built yet: Home, Customers and document intake, the Architecture tab, automatic refresh, comparing returned work with the plan, removing a source, and a tested installer.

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

The tests run scans, corrections, sources and reviews against real SQLite, files and Git, with scripted agent answers. They never call Claude. Drafting a plan item is not covered yet.

## Walk through Cedar DNS

1. Copy `fixtures/cedar-dns` somewhere outside this repository and run `git init` there, then commit it.
2. Create a product named Cedar DNS, add that folder and start the scan.
3. Open Ideas. The PM starts on its first plan by itself. Add "Customers keep asking where to change an MX record." while it works, and it looks again when it is done.
4. **Up next** lists what is in the plan, in rough order. Drag an idea there to change when it happens. Choose any idea to see why the PM ranked it where it did. Drag yours into the order you care about, choose **I like it** on one of the PM's, or **Set aside** what you don't want.
5. In Plan, drag an item to another milestone. It stays where you put it, and the PM plans around it.
6. Open an item to get its storyboard. Enlarge a frame, choose **Change this** and say what is wrong, then **Copy prompt**.
7. In Product > User Interface, select the DNS records screen and tell the PM what it got wrong. Restart the app: the correction is still there.
8. Copy `fixtures/cedar-dns-linked/DomainDetail.tsx` over `src/pages/DomainDetail.tsx` in your copy and choose **Refresh** in Sources. The journey updates, plans that rested on it ask for another look, and the PM reviews the whole plan.

## Folders and GitHub

Add a folder, a GitHub repository, or both. A checkout and its repository become one source whichever you add first. Sources shows how the two differ: commits only on one side, the files they touch and uncommitted work. The PM reads one copy, the folder unless you choose GitHub.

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

Claude never reads your checkout directly. It gets a temporary copy without ignored files, hidden files, dependencies, build output or files that look like credentials. It runs without a shell, edit tools, your plugins or your MCP servers. Reviews may search the web.
