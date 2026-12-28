import { ArrowLeft, Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";
import type { Lane, RoadmapItem } from "../api";
import { useAction, useData, useJob, useUi } from "../state";
import { Area, Badge, Button, JobStatus, Notice, Page, Section } from "../ui";
import { FrameView } from "./FrameView";
import { when } from "./Sources";

const LANES: { lane: Lane; label: string }[] = [
  { lane: "now", label: "Now" },
  { lane: "next", label: "Next" },
  { lane: "later", label: "Later" },
  { lane: "done", label: "Done" },
];

export function Roadmap({ product }: { product: string }) {
  const items = useData<RoadmapItem[]>(product, "list_roadmap").data;
  const { open, go } = useUi();
  if (!items) return null;
  const item = items.find((i) => i.id === open.roadmap);
  if (item) return <Detail key={item.id} product={product} item={item} />;
  return (
    <Page title="Roadmap">
      {!items.length && <p className="mb-4 text-muted">Accept a recommendation from Ideas and it will appear here.</p>}
      <div className="grid grid-cols-4 gap-4">
        {LANES.map(({ lane, label }) => (
          <section key={lane} aria-label={label}>
            <h2 className="mb-2 text-[13px] font-semibold text-muted">{label}</h2>
            <div className="space-y-2">
              {items.filter((i) => i.lane === lane).map((i) => (
                <button key={i.id} type="button" onClick={() => go("roadmap", i.id)} className="block w-full rounded-lg border border-line bg-white p-3 text-left hover:border-brand">
                  <span className="block font-medium">{i.title}</span>
                  <span className="mt-2 flex flex-wrap gap-1">
                    {i.needsReview && <Badge tone="warn">Review</Badge>}
                    {i.handoff?.copiedAt && <Badge>Prompt copied</Badge>}
                  </span>
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
    </Page>
  );
}

function Detail({ product, item }: { product: string; item: RoadmapItem }) {
  const { go, aim } = useUi();
  const { act } = useAction(product);
  const job = useJob(product, `plan:${item.id}`);
  const [frameKey, setFrameKey] = useState<string | null>(item.frames[0]?.key ?? null);
  const frame = item.frames.find((f) => f.key === frameKey) ?? item.frames[0];
  const planned = item.stories.length > 0;

  // A new item has nothing to read yet, so drafting starts by itself. A failed
  // draft does not: that needs a deliberate retry.
  useEffect(() => {
    if (item.planStatus === "none" && !job.running) void job.run("plan_roadmap_item", { id: item.id });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item.id]);
  useEffect(
    () => aim({ id: item.id, label: `Roadmap / ${item.title}${frame ? ` / ${frame.name}` : ""}`, focus: frame ? { kind: "frame", key: frame.key } : null }),
    [aim, item.id, item.title, frame?.key, frame?.name],
  );

  return (
    <Page
      title={item.title}
      actions={
        <>
          <Button onClick={() => go("roadmap", null)}><ArrowLeft size={14} /> Roadmap</Button>
          <select
            aria-label="Lane"
            value={item.lane}
            onChange={(e) => act("move_roadmap_item", { id: item.id, lane: e.target.value, index: 0 })}
            className="rounded-md border border-line bg-white px-2 py-1.5 text-[13px]"
          >
            {LANES.map((l) => <option key={l.lane} value={l.lane}>{l.label}</option>)}
          </select>
          <Button disabled={job.running} onClick={() => job.run("plan_roadmap_item", { id: item.id })}>{planned ? "Redraft plan" : "Draft plan"}</Button>
        </>
      }
    >
      <div className="space-y-2">
        <JobStatus job={job} label="Drafting the plan" />
        {item.error && !job.error && !job.running && <Notice tone="error">{item.error}</Notice>}
        {item.needsReview && (
          <Notice>
            <p><strong>The product changed since this was planned.</strong> {item.needsReview} That does not mean this work is done.</p>
            <button type="button" className="mt-1 font-medium underline" onClick={() => act("clear_review", { record: item.id })}>The plan still stands</button>
          </Notice>
        )}
      </div>
      <p className="mt-4 text-base">{item.outcome}</p>
      {item.ideaIds.map((id) => <button key={id} type="button" className="mt-1 text-[13px] text-link underline" onClick={() => go("ideas", id)}>See the idea behind this</button>)}
      {planned && (
        <>
          <Section title={item.stories.length === 1 ? "User story" : "User stories"}>
            <div className="space-y-3">{item.stories.map((s, i) => <div key={i} className="border-l-2 border-brand pl-3"><p className="text-[15px]">{s.story}</p><p className="mt-1 text-muted">If it goes wrong: {s.failurePath}</p></div>)}</div>
          </Section>
          {frame && (
            <Section title="Proposed flow">
              <div role="tablist" aria-label="Frames" className="mb-3 flex flex-wrap gap-1.5">
                {item.frames.map((f, i) => (
                  <button
                    key={f.key}
                    role="tab"
                    type="button"
                    aria-selected={f.key === frame.key}
                    onClick={() => setFrameKey(f.key)}
                    className={`rounded-md border px-2.5 py-1 ${f.key === frame.key ? "border-brand bg-brand-soft font-medium text-link" : "border-line bg-white"}`}
                  >
                    {i + 1}. {f.name}
                  </button>
                ))}
              </div>
              <div className="mb-2 flex items-center gap-2 text-[13px] text-muted">
                <Badge tone={frame.kind === "proposed" ? "brand" : "plain"}>{frame.kind === "proposed" ? "Proposed" : "As it is today"}</Badge>
                Sketch, not a screenshot. {frame.goal}
              </div>
              <FrameView frame={frame} onGo={setFrameKey} />
              {frame.assumptions.length > 0 && <p className="mt-2 text-[13px] text-muted">Assumes: {frame.assumptions.join(" ")}</p>}
            </Section>
          )}
          <div className="grid grid-cols-2 gap-x-8">
            <Section title="In scope"><p>{item.scope}</p></Section>
            <Section title="Left alone"><p>{item.exclusions}</p></Section>
            <Section title="Risks"><p>{item.risks}</p></Section>
            <Section title="How we would know it helped"><p>{item.successCheck}</p></Section>
          </div>
        </>
      )}
      {item.handoff && <Handoff key={item.handoff.id} product={product} item={item} handoff={item.handoff} />}
    </Page>
  );
}

function Handoff({ product, item, handoff }: { product: string; item: RoadmapItem; handoff: NonNullable<RoadmapItem["handoff"]> }) {
  const { act } = useAction(product);
  const { setJob } = useUi();
  const [text, setText] = useState(handoff.prompt);
  const [copied, setCopied] = useState(false);
  const edited = text !== handoff.prompt;

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
    } catch (e) {
      setJob(`action:${product}`, { step: "", error: `The prompt could not be copied: ${e}. Select the text and copy it yourself.` });
      return;
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 2500);
    await act("mark_copied", { handoff: handoff.id, prompt: text });
  }

  return (
    <Section title="Prompt for your coding agent" aside={handoff.copiedAt && <span className="text-[13px] text-muted">Last copied {when(handoff.copiedAt)}</span>}>
      {handoff.stale && <div className="mb-2"><Notice>This prompt was written before the latest change to the plan or the product. Check it, or redraft the plan, before using it.</Notice></div>}
      <Area rows={16} aria-label="Prompt" value={text} onChange={(e) => setText(e.target.value)} className="font-mono text-[13px] leading-relaxed" />
      <div className="mt-2 flex gap-2">
        {edited && <Button onClick={() => act("edit_prompt", { id: item.id, revision: item.revision, prompt: text })}>Save edits</Button>}
        {edited && <Button onClick={() => setText(handoff.prompt)}>Discard edits</Button>}
        <Button primary disabled={!text.trim()} onClick={copy} className="ml-auto">{copied ? <Check size={15} /> : <Copy size={15} />} {copied ? "Copied" : "Copy prompt"}</Button>
      </div>
    </Section>
  );
}
