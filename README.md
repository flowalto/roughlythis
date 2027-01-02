# Roughly This

A local desktop product manager for founders who already use a coding agent. Drop in half-formed ideas. It reads your product, ranks your ideas alongside its own, lays out a plan and sketches every screen that would change. You change what you disagree with, then send the work to your coding agent's inbox.

There are no Roughly This servers. Your data stays in SQLite on your computer. The thinking is done by your own Claude Code, which sends the material for each request to Anthropic.

## Status

Early. The main flow works on Windows: create a product, scan your checkout, correct what the scan got wrong, add ideas, get them ranked and planned, move or refuse what you disagree with, see the storyboard for an item, send it to Claude Code or copy its prompt, and rescan after the code changes.

Not built yet: Home, Customers and document intake, the Architecture tab, automatic refresh of what the PM knows about the product, removing a source, and a tested installer.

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

Once you have followed the walkthrough below, `npm run try` opens what you are building on a throwaway copy of that Roughly This product. With `npm run try -- --fresh` it opens empty, as on a first run. The copy is deleted when you close the window. Your real data and checkout are not touched.

## Check it

```sh
npm run build
cd src-tauri
cargo test
cargo clippy --all-targets
```

The tests run scans, corrections, sources and reviews against real SQLite, files and Git, with scripted agent answers. They never call Claude. Drafting a plan item is not covered yet.

## Walk through it on itself

Roughly This is its own example.

1. Create a product named Roughly This.
2. Add your checkout of this repository as its folder and start the scan.
3. Open Ideas. The PM starts on its first plan by itself. Add "Let me paste a screenshot as an idea" while it works, and it looks again when it is done.
4. **Up next** lists what is in the plan, under the milestones it is for. Drag an idea to change when it happens, or choose its **X** to take it out of the plan and back to the table it came from. **Updated** is when an idea was added or you last said something about it. If the PM thinks two ideas are the same work, **Merge** makes them one and **Split out** undoes it. Choose any idea to see why the PM ranked it where it did. Drag yours into the order you care about, choose **I like it** on one of the PM's, or **Set aside** what you don't want.
5. In Plan, drag an item to another milestone. It stays where you put it, and the PM plans around it.
6. Open an item to get its storyboard. Enlarge a frame, choose **Change this** and say what is wrong, then **Send to Claude Code**. To hand over several at once, or copy them as one prompt, choose **Send several** in Plan.
7. In Product > User Interface, select the Ideas screen and tell the PM what it got wrong. Restart the app: the correction is still there.
8. Start Claude Code in your checkout and tell it "I dropped something in your inbox." The item shows when it has been picked up, and what Claude Code wrote when it finished. Then choose **Refresh** in Sources. What the PM knows about the product updates, plans that rested on what changed ask for another look, and the PM reviews the whole plan.

## Finished work

The PM looks on GitHub for work that is finished and takes it off Ideas and Plan: when you open a product, when you come back to the window, every ten minutes while it is open, and when you choose **Look again** or **Plan again**. It reads the commits since its last look and the code they left. Something counts as finished only when every part you asked for is in commits on the default branch, so push before you expect it to go. It moves to **Done** on Ideas and Plan, with a sentence on what is there now, and nothing asks you to confirm it. If something in there is wrong, choose **Comment** and say so: the PM puts it back on the list, and the same commits cannot finish it again. **Not built after all** on the item does the same without Claude. With nothing new on GitHub, Claude is not called.

## Folders and GitHub

A product has to be on GitHub, because that is where the PM sees what is finished. Add your checkout, its GitHub repository, or both. Once one is connected you can add plain folders too, such as one with notes. A checkout and its repository become one source whichever you add first. Sources shows how the two differ: commits only on one side, the files they touch and uncommitted work. The PM reads one copy, the folder unless you choose GitHub.

GitHub is read with the login your GitHub CLI already has. Public repositories work without one. Your checkout is never fetched into or pulled: comparisons happen in a cache in the app's own data folder.

## Your coding agent's inbox

One folder is the main one: where Claude Code works. The first folder you add becomes it, and you can choose another in Sources. Roughly This writes two things there and nothing else:

- a short section in `CLAUDE.md`, between two `roughly-this` comments, that says where the inbox is. The rest of the file is never touched, and if the comments are damaged the file is left alone. Commit it, so that worktrees have it too.
- `.roughlythis/`, which Git ignores.

**Send to Claude Code** leaves one folder in `.roughlythis/inbox/` with the prompt, the background, and the wireframes as pictures. Claude Code moves it to `active/` when it starts and to `done/` when it finishes, with a `result.md` that the app shows you. It claims the folder before moving it, so two sessions cannot take the same item. Items sent together get a folder each, and Claude Code takes them all and builds them in order, one at a time. Worktrees use the inbox in the main checkout, which Claude Code asks your permission to reach. Start it with `claude --add-dir <main checkout>` to allow that once.

Untick folders that are not your product, such as samples or test data.

## How it is put together

| Path | Responsibility |
| --- | --- |
| `src/` | React interface |
| `src-tauri/src/store/` | The only code that writes. One database per product. Observations, corrections and strategy are stored separately. |
| `src-tauri/src/repos.rs` | Decides which copy of a source is read, and compares a folder with GitHub |
| `src-tauri/src/scan.rs` | Finds permitted files, detects changes and stages a temporary copy for Claude to read |
| `src-tauri/src/agent.rs` | The only code that knows about the Claude Code CLI |
| `src-tauri/src/pm.rs` | Gathers context, asks for a structured answer and validates it |
| `src-tauri/src/inbox.rs` | Leaves work for the coding agent, and is the only code that writes in your folder |
| `prompts/` | The PM's default instructions, editable in Settings. `prompts/inbox/` is what the coding agent is told |

Claude never reads your checkout directly. It gets a temporary copy without ignored files, hidden files, dependencies, build output or files that look like credentials. It runs without a shell, edit tools, your plugins or your MCP servers. Reviews may search the web.
