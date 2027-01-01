// npm run try: builds the working tree and opens it on a throwaway copy of the real
// Roughly This product. Nothing done in that window reaches the real data or checkout.
// With --fresh it opens empty, as on a first run.

import { execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";

const PRODUCT = "Roughly This";
const PREFIX = "roughly-this-try-";
const fresh = process.argv.includes("--fresh");
const repo = resolve(import.meta.dirname, "..");
const live = join(
  process.platform === "win32" ? process.env.APPDATA : process.platform === "darwin" ? join(homedir(), "Library/Application Support") : (process.env.XDG_DATA_HOME ?? join(homedir(), ".local/share")),
  "com.roughlythis.desktop",
);

const run = (program, args, options = {}) => execFileSync(program, args, { cwd: repo, encoding: "utf8", ...options });
const git = (folder, ...args) => run("git", ["-C", folder, ...args]).trim();
const stop = (why) => {
  console.error(why);
  process.exit(1);
};
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code === "EPERM";
  }
};
const remove = (folder) => {
  try {
    rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  } catch (e) {
    console.error(`${folder} could not be deleted (${e.code}). The next run tries again.`);
  }
};
/** SQLite's own copy, whole even while the app has the database open. */
const copy = (from, to) => {
  const db = new DatabaseSync(from, { readOnly: true });
  db.prepare("VACUUM INTO ?").run(to);
  db.close();
  return new DatabaseSync(to);
};

// Left by runs that were killed. The script and the window each hold a run open.
for (const name of readdirSync(tmpdir()).filter((n) => n.startsWith(PREFIX))) {
  const lock = join(tmpdir(), name, "pids");
  if (!(existsSync(lock) ? readFileSync(lock, "utf8").split("\n").filter(Boolean).map(Number) : []).some(alive)) remove(join(tmpdir(), name));
}

if (!existsSync(join(live, "app.db"))) stop(`There is no Roughly This data in ${live}.`);
const trial = mkdtempSync(join(tmpdir(), PREFIX));
const pids = join(trial, "pids");
writeFileSync(pids, `${process.pid}\n`);
process.on("exit", () => remove(trial));

/** Sending work writes in the main folder, and an agent there may push. So the app is
 *  given a clone with no remote. */
const cloned = (from, name) => {
  const clone = join(trial, name);
  run("git", ["clone", "--quiet", from, clone]);
  git(clone, "remote", "remove", "origin");
  return clone;
};

const data = join(trial, "data");
mkdirSync(join(data, "products"), { recursive: true });
const app = copy(join(live, "app.db"), join(data, "app.db"));
let about;
if (fresh) {
  // As someone new meets it, except that it finds Claude Code where this one does.
  app.exec("DELETE FROM products; DELETE FROM preferences WHERE key<>'claude_path'");
  app.close();
  const clone = cloned(repo, "roughlythis");
  // A product has to be on GitHub. This can be read from there and never pushed to.
  git(clone, "remote", "add", "origin", git(repo, "remote", "get-url", "origin"));
  git(clone, "remote", "set-url", "--push", "origin", "no-push");
  about = `with no products yet. When it asks for a folder, give it this clone:\n\n  ${clone}\n`;
} else {
  app.prepare("DELETE FROM products WHERE name<>?").run(PRODUCT);
  const products = app.prepare("SELECT id FROM products").all();
  app.close();
  if (products.length !== 1) stop(`The app has ${products.length} products named ${PRODUCT}. It needs exactly one.`);
  const [{ id }] = products;
  mkdirSync(join(data, "products", id));
  const product = copy(join(live, "products", id, "product.db"), join(data, "products", id, "product.db"));
  for (const source of product.prepare("SELECT id, path FROM sources WHERE path NOT LIKE 'github.com/%'").all()) {
    if (!existsSync(join(source.path, ".git"))) stop(`${source.path} is not a Git checkout, so it cannot be copied.`);
    product.prepare("UPDATE sources SET path=? WHERE id=?").run(cloned(source.path, source.id), source.id);
  }
  product.close();
  if (existsSync(join(live, "prompts"))) cpSync(join(live, "prompts"), join(data, "prompts"), { recursive: true });
  about = `on a copy of ${PRODUCT}.`;
}

/** The folder is chosen by hand in a fresh run, so the real one can be picked by mistake. */
const pickedReal = () =>
  readdirSync(join(data, "products")).some((id) => {
    const db = new DatabaseSync(join(data, "products", id, "product.db"), { readOnly: true });
    const paths = db.prepare("SELECT path FROM sources").all();
    db.close();
    return paths.some((s) => resolve(s.path).toLowerCase() === repo.toLowerCase());
  });

// The interface is built in and the target folder is its own, so this never meets
// `npm run tauri dev`, which may be open on the real product.
const { target_directory } = JSON.parse(run("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: join(repo, "src-tauri"), maxBuffer: 1 << 26 }));
const target = join(target_directory, "try");
run(process.execPath, [join(repo, "node_modules/@tauri-apps/cli/tauri.js"), "build", "--debug", "--no-bundle"], { stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: target } });

const changed = git(repo, "status", "--porcelain") ? " plus uncommitted changes" : "";
console.log(`Trying ${git(repo, "log", "-1", "--format=%h %s")}${changed}, ${about}\nClosing the window deletes everything it holds.`);
const window = spawn(join(target, "debug", process.platform === "win32" ? "roughly-this.exe" : "roughly-this"), {
  stdio: "inherit",
  env: { ...process.env, ROUGHLY_THIS_DATA_DIR: data, WEBVIEW2_USER_DATA_FOLDER: join(trial, "webview") },
});
writeFileSync(pids, `${process.pid}\n${window.pid}\n`);
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => window.kill());
window.on("error", (e) => stop(`The app did not start: ${e.message}`));
window.on("exit", (code) => {
  if (pickedReal()) console.warn(`That run used the real checkout, ${repo}. Look at CLAUDE.md and .roughlythis there.`);
  process.exit(code ?? 0);
});
