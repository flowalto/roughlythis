import { useQuery } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, RefreshCw } from "lucide-react";
import { useState } from "react";
import { invoke, type ScanOutcome, type Source, type Survey } from "../api";
import { useAction, useData, useJob, useUi } from "../state";
import { Badge, Button, JobStatus, Notice, Page, Section } from "../ui";

export const when = (iso: string | null) => (iso ? new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "never");

export function Sources({ product }: { product: string }) {
  const sources = useData<Source[]>(product, "list_sources");
  const { act } = useAction(product);
  return (
    <Page
      title="Sources"
      actions={
        <Button
          onClick={async () => {
            const path = await open({ directory: true });
            if (path) await act("add_source", { path });
          }}
        >
          <FolderOpen size={15} /> Add folder
        </Button>
      }
    >
      {sources.data?.length === 0 && <p className="text-muted">No sources yet. Add the folder that holds your product and the PM can work from what exists today.</p>}
      <div className="space-y-4">{sources.data?.map((s) => <SourceCard key={s.id} product={product} source={s} />)}</div>
    </Page>
  );
}

function SourceCard({ product, source }: { product: string; source: Source }) {
  const job = useJob(product, `scan:${product}`);
  const go = useUi((s) => s.go);
  const [unchanged, setUnchanged] = useState(false);
  const first = !source.baselineAt;
  // Before anything is sent: exactly what will be read, and what will not.
  const preview = useQuery({
    queryKey: ["preview", source.path],
    queryFn: () => invoke<Survey>("preview_source", { path: source.path }),
    enabled: first,
    staleTime: 0,
  });
  const files = preview.data ? Object.keys(preview.data.manifest) : [];
  const scan = source.lastScan;

  async function run() {
    setUnchanged(false);
    const result = await job.run<ScanOutcome>("scan_source", { source: source.id });
    setUnchanged(result?.outcome === "unchanged");
  }

  return (
    <article className="rounded-lg border border-line bg-white p-5">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 className="break-all font-semibold">{source.path}</h2>
          <p className="mt-1 text-[13px] text-muted">
            {source.kind === "git" ? "Git checkout" : "Folder"}
            {scan?.branch && `, branch ${scan.branch}`}
            {scan?.commitSha && ` at ${scan.commitSha.slice(0, 7)}`}
            {scan?.dirty && ", with uncommitted changes"}. Last successful scan: {when(source.baselineAt)}
          </p>
        </div>
        <Button primary={first} disabled={job.running} onClick={run}>
          <RefreshCw size={14} /> {first ? "Start scan" : "Refresh"}
        </Button>
      </div>
      <div className="mt-3 space-y-2">
        <JobStatus job={job} label="Scanning" />
        {unchanged && <Notice tone="pine">Nothing has changed since the last scan, so Claude was not called.</Notice>}
        {scan && (scan.status === "failed" || scan.status === "cancelled") && !job.running && !job.error && (
          <Notice>The last scan did not finish: {scan.error}. {first ? "" : "The findings below are from the last good scan."}</Notice>
        )}
      </div>
      {first && !job.running && (
        <Section title="What will be read">
          {preview.error ? <Notice tone="brick">{String(preview.error)}</Notice> : !preview.data ? <p className="text-muted">Checking the folder…</p> : (
            <>
              <p>
                {files.length} text files will be copied to a temporary folder and read by your own Claude Code, which sends what it reads to Anthropic. Ignored files,
                dependencies, build output, images and files that look like credentials are left out.
              </p>
              <details className="mt-2">
                <summary className="cursor-pointer text-pine">See the files</summary>
                <ul className="mt-1 max-h-52 overflow-y-auto font-mono text-xs leading-relaxed">{files.map((f) => <li key={f}>{f}</li>)}</ul>
              </details>
              <Gaps gaps={preview.data.gaps} />
            </>
          )}
        </Section>
      )}
      {scan?.status === "complete" && (
        <>
          {scan.changes.length > 0 && (
            <Section title="What changed" aside={<button type="button" className="text-[13px] text-pine underline" onClick={() => go("ideas")}>See affected ideas</button>}>
              <ul className="list-disc space-y-1 pl-5">{scan.changes.map((c) => <li key={c}>{c}</li>)}</ul>
            </Section>
          )}
          <Gaps gaps={scan.gaps} />
        </>
      )}
    </article>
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
