import { useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, GitBranch, RefreshCw } from "lucide-react";
import { type ReactNode, useState } from "react";
import { type Copy, invoke, type Link, type ScanOutcome, type Source, type Survey, type Tip } from "../api";
import { useAction, useData, useJob, useReview, useUi } from "../state";
import { Badge, Button, JobStatus, Notice, Page, Section } from "../ui";
import { FolderNote, setUpNote } from "./Inbox";
import { RepoPicker } from "./RepoPicker";

export const when = (iso: string | number | null) => (iso ? new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "never");
const count = (n: number, noun: string) => `${n} ${noun}${n === 1 ? "" : "s"}`;
const onlyOnGitHub = (s: Source) => !!s.repo && s.path === `github.com/${s.repo}`;

export function Sources({ product }: { product: string }) {
  const sources = useData<Source[]>(product, "list_sources");
  const { act } = useAction(product);
  const [picking, setPicking] = useState(false);
  return (
    <Page
      title="Sources"
      actions={
        <>
          <Button onClick={() => setPicking(true)}><GitBranch size={15} /> Connect GitHub</Button>
          <AddFolder product={product}>Add folder</AddFolder>
        </>
      }
    >
      {picking && (
        <div className="mb-4">
          <RepoPicker
            onCancel={() => setPicking(false)}
            onPick={async (repo) => {
              if (await act("add_github_source", { repo })) setPicking(false);
            }}
          />
        </div>
      )}
      <div className="mb-4 empty:hidden"><FolderNote product={product} /></div>
      {sources.data?.length === 0 && !picking && (
        <p className="text-muted">No sources yet. Add your checkout of the product, or its GitHub repository. The PM can then work from what exists today, and see on GitHub what is finished.</p>
      )}
      {!!sources.data?.length && !sources.data.some((s) => s.repo) && (
        <div className="mb-4"><Notice>This product isn't on GitHub yet, and that is where I see what is finished. Connect it to scan and plan again. Everything here is kept.</Notice></div>
      )}
      <div className="space-y-4">{sources.data?.map((s) => <SourceCard key={s.id} product={product} source={s} />)}</div>
    </Page>
  );
}

function AddFolder({ product, children }: { product: string; children: ReactNode }) {
  const { act } = useAction(product);
  const setNote = useUi((s) => s.setNote);
  return (
    <Button
      onClick={async () => {
        const path = await open({ directory: true });
        const note = path && setUpNote(await act("add_source", { path }));
        if (note) setNote(product, note);
      }}
    >
      <FolderOpen size={15} /> {children}
    </Button>
  );
}

function SourceCard({ product, source }: { product: string; source: Source }) {
  const job = useJob(product, `scan:${product}`);
  const review = useReview(product);
  const go = useUi((s) => s.go);
  const [unchanged, setUnchanged] = useState(false);
  const first = !source.baselineAt;
  const scan = source.lastScan;
  const switched = !first && scan?.status === "complete" && scan.reads !== source.reads;

  async function run() {
    setUnchanged(false);
    const result = await job.run<ScanOutcome>("scan_source", { source: source.id });
    setUnchanged(result?.outcome === "unchanged");
    // The first scan is followed by the first review, which starts itself.
    if (!first && result?.outcome === "updated" && result.changes.length) void review.start(`The code changed:\n${result.changes.join("\n")}`);
  }

  return (
    <article className="rounded-lg border border-line bg-white p-5">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 className="break-all font-semibold">{source.repo ?? source.path}</h2>
          <p className="mt-1 text-[13px] text-muted">
            Last successful scan: {when(source.baselineAt)}
            {scan?.status === "complete" && scan.commitSha && `, ${scan.reads === "github" ? "from GitHub" : "from this computer"} at ${scan.commitSha.slice(0, 7)}${scan.dirty ? " with uncommitted changes" : ""}`}
          </p>
        </div>
        <Button primary={first || switched} disabled={job.running} onClick={run}>
          <RefreshCw size={14} /> {first ? "Start scan" : "Refresh"}
        </Button>
      </div>
      <Copies product={product} source={source} />
      {!onlyOnGitHub(source) && <MainFolder product={product} source={source} />}
      <div className="mt-3 space-y-2">
        <JobStatus job={job} label="Scanning" />
        {switched && !job.running && <Notice>The last scan read the other copy. Refresh to bring the product pages in line with this one.</Notice>}
        {unchanged && <Notice tone="brand">Nothing has changed since the last scan, so Claude was not called.</Notice>}
        {scan && (scan.status === "failed" || scan.status === "cancelled") && !job.running && !job.error && (
          <Notice>The last scan did not finish: {scan.error}. {first ? "" : "The findings below are from the last good scan."}</Notice>
        )}
      </div>
      {!job.running && <WhatIsRead product={product} source={source} first={first} />}
      {scan?.status === "complete" && (
        <>
          {scan.changes.length > 0 && (
            <Section title="What changed" aside={<button type="button" className="text-[13px] text-link underline" onClick={() => go("roadmap")}>See the plan</button>}>
              <ul className="list-disc space-y-1 pl-5">{scan.changes.map((c) => <li key={c}>{c}</li>)}</ul>
            </Section>
          )}
          <Gaps gaps={scan.gaps} />
        </>
      )}
    </article>
  );
}

/** Whether the coding agent gets its work here. */
function MainFolder({ product, source }: { product: string; source: Source }) {
  const { act } = useAction(product);
  const setNote = useUi((s) => s.setNote);
  if (source.main) {
    return <p className="mt-3 text-[13px] text-muted"><Badge tone="brand">Main folder</Badge> Claude Code works here. What you send it goes to <span className="font-mono text-xs">.roughlythis/inbox</span>.</p>;
  }
  return (
    <p className="mt-3 text-[13px] text-muted">
      <button
        type="button"
        className="text-link underline"
        onClick={async () => {
          const note = setUpNote(await act("set_main_source", { id: source.id }));
          if (note) setNote(product, note);
        }}
      >
        Make this the main folder
      </button>{" "}
      if it is where Claude Code works. It gets an inbox here, and a short section in CLAUDE.md about how to use it.
    </p>
  );
}

/** Both copies side by side, how they differ, and which one the PM reads. */
function Copies({ product, source }: { product: string; source: Source }) {
  const client = useQueryClient();
  const { act } = useAction(product);
  const args = { source: source.id, now: false };
  const link = useData<Link>(product, "compare_source", args);
  const [checking, setChecking] = useState(false);
  const found = link.data;
  const set = (change: Partial<Pick<Source, "reads" | "gitRef">>) =>
    act("set_source", { id: source.id, reads: source.reads, gitRef: source.gitRef, skip: source.skip, ...change });

  async function check() {
    setChecking(true);
    try {
      client.setQueryData([product, "compare_source", args], await invoke<Link>("compare_source", { product, ...args, now: true }));
    } finally {
      setChecking(false);
    }
  }

  const both = !!source.repo && !onlyOnGitHub(source);
  const row = (copy: Copy, title: string, detail: ReactNode, aside?: ReactNode) => (
    <li className="flex items-start gap-3 py-2.5">
      {both && (
        <input type="radio" name={`reads-${source.id}`} aria-label={`The PM reads ${title}`} checked={source.reads === copy} onChange={() => set({ reads: copy })} className="mt-1" />
      )}
      <div className="min-w-0 flex-1">
        <p className="font-medium">{title} {both && source.reads === copy && <Badge tone="brand">The PM reads this one</Badge>}</p>
        <p className="break-words text-[13px] text-muted">{detail}</p>
      </div>
      {aside}
    </li>
  );
  const at = (tip: Tip | null | undefined) => tip && `${tip.branch ?? "no branch"} at ${tip.commit.slice(0, 7)}`;

  return (
    <div className="mt-3">
      <ul className="divide-y divide-line border-y border-line">
        {onlyOnGitHub(source)
          ? row("local", "This computer", "No folder yet. Add your checkout and it is linked to this repository.", <AddFolder product={product}>Add its folder</AddFolder>)
          : row("local", "This computer", <>{source.path}{found?.local && <>, {at(found.local)}</>}{!!found?.uncommitted.length && `, ${count(found.uncommitted.length, "uncommitted file")}`}</>)}
        {source.repo
          ? row(
              "github",
              "GitHub",
              found?.github ? <>{source.repo}, {at(found.github)}. Checked {when(found.checkedAt)}</> : link.isLoading ? "Checking…" : source.repo,
              <div className="flex shrink-0 items-center gap-2">
                {!!found && found.branches.length > 1 && (
                  <select aria-label="GitHub branch" value={source.gitRef ?? found.github?.branch ?? ""} onChange={(e) => set({ gitRef: e.target.value })} className="max-w-44 rounded-md border border-line bg-white px-2 py-1.5 text-[13px]">
                    {found.branches.map((b) => <option key={b}>{b}</option>)}
                  </select>
                )}
                <Button disabled={checking} onClick={check}>{checking ? "Checking" : "Check now"}</Button>
              </div>,
            )
          : source.kind === "git" && row("github", "GitHub", "This checkout has no GitHub remote.")}
      </ul>
      <div className="mt-3 space-y-2">
        {link.error && <Notice tone="error">{String(link.error)}</Notice>}
        {found?.problem && <Notice>{found.problem}</Notice>}
        {found && both && <Difference link={found} reads={source.reads} onSwitch={(reads) => set({ reads })} />}
      </div>
    </div>
  );
}

function Difference({ link, reads, onSwitch }: { link: Link; reads: Copy; onSwitch: (reads: Copy) => void }) {
  if (!link.local || !link.github) return null;
  if (link.unrelated) return <Notice tone="error">These two copies share no history. Check that the folder really is this repository.</Notice>;
  const { ahead, behind } = link;
  const same = link.local.commit === link.github.commit;
  // A failed comparison is not the same as no difference.
  if (!same && !ahead && !behind) return null;
  const pending = link.uncommitted.length;
  const stale = reads === "local" ? behind : ahead;
  return (
    <>
      <p>
        {same && !pending && (link.problem ? "Both copies matched when GitHub was last checked." : "Both copies match.")}
        {same && !!pending && `Same commit in both. This computer also has ${count(pending, "uncommitted file")}.`}
        {!same && [behind && `GitHub has ${count(behind, "commit")} this computer does not.`, ahead && `This computer has ${count(ahead, "commit")} not on this GitHub branch.`, pending && `${count(pending, "file")} here ${pending === 1 ? "is" : "are"} uncommitted.`].filter(Boolean).join(" ")}
      </p>
      <Files title="Changed on GitHub" files={link.incoming} />
      <Files title="Changed in commits on this computer" files={link.outgoing} />
      <Files title="Uncommitted" files={link.uncommitted} />
      {stale > 0 && (
        <Notice>
          The PM is reading the {reads === "local" ? "copy on this computer" : "GitHub copy"}, which is missing {count(stale, "commit")}.{" "}
          <button type="button" className="font-medium underline" onClick={() => onSwitch(reads === "local" ? "github" : "local")}>
            Read {reads === "local" ? "GitHub" : "this computer"} instead
          </button>
        </Notice>
      )}
    </>
  );
}

function Files({ title, files }: { title: string; files: string[] }) {
  if (!files.length) return null;
  return (
    <details>
      <summary className="cursor-pointer text-[13px] text-link">{title}: {count(files.length, "file")}</summary>
      <ul className="mt-1 max-h-52 overflow-y-auto pl-4 font-mono text-xs leading-relaxed">{files.map((f) => <li key={f}>{f}</li>)}</ul>
    </details>
  );
}

/** Before anything is sent: exactly what will be read, and what will not. */
function WhatIsRead({ product, source, first }: { product: string; source: Source; first: boolean }) {
  const { act } = useAction(product);
  const [shown, setShown] = useState(first);
  if (!shown) {
    return <button type="button" className="mt-3 text-[13px] text-link underline" onClick={() => setShown(true)}>{source.skip.length ? `What is read (${count(source.skip.length, "folder")} left out)` : "What is read"}</button>;
  }
  return <Reading product={product} source={source} onSkip={(skip) => act("set_source", { id: source.id, reads: source.reads, gitRef: source.gitRef, skip })} />;
}

function Reading({ product, source, onSkip }: { product: string; source: Source; onSkip: (skip: string[]) => void }) {
  const preview = useData<Survey>(product, "preview_source", { source: source.id });
  const files = Object.keys(preview.data?.manifest ?? {});
  const folders = new Map<string, number>();
  for (const f of files) if (f.includes("/")) folders.set(f.split("/")[0], (folders.get(f.split("/")[0]) ?? 0) + 1);
  const names = [...new Set([...folders.keys(), ...source.skip])].sort();
  return (
    <Section title="What is read">
      {preview.error ? <Notice tone="error">{String(preview.error)}</Notice> : !preview.data ? <p className="text-muted">Checking the files…</p> : (
        <>
          <p>
            {count(files.length, "text file")} will be copied to a temporary folder and read by your own Claude Code, which sends what it reads to Anthropic. Ignored files,
            dependencies, build output, images and files that look like credentials are left out.
          </p>
          {names.length > 0 && (
            <fieldset className="mt-3">
              <legend className="mb-1.5">Folders the PM reads. Leave out samples, test data or anything that is not your product.</legend>
              <div className="flex flex-wrap gap-x-5 gap-y-1.5">
                {names.map((name) => (
                  <label key={name} className="flex items-center gap-1.5">
                    <input type="checkbox" checked={!source.skip.includes(name)} onChange={(e) => onSkip(e.target.checked ? source.skip.filter((s) => s !== name) : [...source.skip, name])} />
                    <span className="font-mono text-xs">{name}</span>
                    <span className="text-[13px] text-muted">{folders.get(name) ?? "left out"}</span>
                  </label>
                ))}
              </div>
            </fieldset>
          )}
          <details className="mt-3">
            <summary className="cursor-pointer text-link">See the files</summary>
            <ul className="mt-1 max-h-52 overflow-y-auto font-mono text-xs leading-relaxed">{files.map((f) => <li key={f}>{f}</li>)}</ul>
          </details>
          <Gaps gaps={preview.data.gaps} />
        </>
      )}
    </Section>
  );
}

function Gaps({ gaps }: { gaps: string[] }) {
  if (!gaps.length) return null;
  return (
    <Section title="Still unknown" aside={<Badge>{gaps.length}</Badge>}>
      <ul className="list-disc space-y-1 pl-5 text-muted">{gaps.map((g) => <li key={g}>{g}</li>)}</ul>
    </Section>
  );
}
