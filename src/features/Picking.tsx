import { Check, Copy, Inbox } from "lucide-react";
import { useState } from "react";
import type { Progress, RoadmapItem } from "../api";
import { isRunning, useAction, useStartJob, useUi } from "../state";
import { Button, Notice } from "../ui";
import { useSend } from "./Inbox";

/** Why an item cannot be picked, if it cannot. */
export const unpickable = (i: RoadmapItem, sent?: Progress) =>
  i.builtAt ? "Built" : sent?.state === "active" ? "Claude Code is working on this now" : null;

/** Moves the keyboard to something that is only just being shown. */
const focus = (id: string) => requestAnimationFrame(() => document.getElementById(id)?.focus());

const names = (items: RoadmapItem[]) => items.map((i) => i.title).join(", ");

const isDrafting = (i: RoadmapItem, jobs: ReturnType<typeof useUi.getState>["jobs"]) => i.planStatus === "drafting" || isRunning(jobs[`plan:${i.id}`]);

/** Stands alone: whoever gets it may have no inbox to look in. */
const together = (items: RoadmapItem[]) =>
  items.length === 1
    ? items[0].handoff!.prompt
    : [
        `There are ${items.length} pieces of work below. Build them in this order. Finish and check each one before you start the next, and give the last the same care as the first. When you are done, report on each one separately.`,
        ...items.map((i, n) => `# ${n + 1} of ${items.length}: ${i.title}\n\n${i.handoff!.prompt.trim()}`),
      ].join("\n\n---\n\n");

export function PickButton() {
  const pick = useUi((s) => s.pick);
  return <Button id="pick-several" onClick={() => { pick([]); focus("picked"); }}>Send several</Button>;
}

/** What is picked, in the order of the plan, and what can be done with it. */
export function Picked({ product, items }: { product: string; items: RoadmapItem[] }) {
  const { jobs, pick, setHanded, setJob } = useUi();
  const { act } = useAction(product);
  const start = useStartJob(product);
  const send = useSend(product);
  const [sending, setSending] = useState(false);
  const [copied, setCopied] = useState(false);
  const drafting = items.filter((i) => isDrafting(i, jobs));
  const missing = items.filter((i) => !i.handoff && !drafting.includes(i));
  const failed = missing.filter((i) => i.error);
  const waiting = missing.filter((i) => !i.error);
  const stale = items.filter((i) => i.handoff?.stale && !drafting.includes(i));
  const ready = items.length > 0 && drafting.length + missing.length === 0;

  async function draft() {
    for (const { id } of missing) {
      // One at a time, and only what is still wanted when its turn comes.
      if (useUi.getState().picked?.includes(id)) await start(`plan:${id}`, "plan_roadmap_item", { id });
    }
  }

  async function hand() {
    setSending(true);
    const done = await send(items.map((item) => ({ item, prompt: item.handoff!.prompt })));
    setSending(false);
    if (useUi.getState().product !== product) return;
    if (!done) {
      // The reason is at the top of the page.
      document.getElementById("picked")?.closest("main")?.scrollTo(0, 0);
      return;
    }
    pick(null);
    setHanded(items.length === 1 ? `I dropped something in your inbox: ${items[0].title}.` : `I dropped ${items.length} items in your inbox, starting with ${items[0].title}.`);
    focus("handed");
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(together(items));
    } catch (e) {
      setJob(`action:${product}`, { step: "", error: `The prompt could not be copied: ${e}.` });
      return;
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 2500);
    for (const { handoff } of items) await act("mark_copied", { handoff: handoff!.id, prompt: handoff!.prompt });
  }

  const [label, run] =
    drafting.length > 0 ? ["Drafting"]
    : missing.length > 0 ? [missing.length === 1 ? "Draft the missing one" : `Draft the ${missing.length} missing`, draft]
    : sending ? ["Sending"]
    : [items.length > 0 ? `Send ${items.length} to Claude Code` : "Send to Claude Code", ready ? hand : undefined];

  return (
    <section aria-label="Picked" className="sticky top-0 z-10 mb-4 rounded-lg border border-line bg-white p-3 shadow-sm">
      <div className="flex flex-wrap items-center gap-2">
        <h2 id="picked" tabIndex={-1} aria-live="polite" className="flex-1 font-semibold outline-none">{items.length > 0 ? `${items.length} picked` : "Pick what to send"}</h2>
        {/* Never `disabled`: that would drop the keyboard's place each time drafting starts. */}
        <Button primary aria-disabled={!run} onClick={run} className="aria-disabled:cursor-not-allowed aria-disabled:opacity-50">{run === hand && <Inbox size={15} />} {label}</Button>
        <Button disabled={!ready || sending} onClick={copy}>{copied ? <Check size={15} /> : <Copy size={15} />} {copied ? "Copied" : "Copy as one prompt"}</Button>
        <Button disabled={sending} onClick={() => { pick(null); focus("pick-several"); }}>Cancel</Button>
      </div>
      <div role="status" className="mt-1 space-y-1 text-[13px] empty:hidden">
        {drafting.map((i) => <p key={i.id}>Drafting {i.title}{jobs[`plan:${i.id}`]?.step && `: ${jobs[`plan:${i.id}`].step}`}</p>)}
        {waiting.length > 0 && <p>{waiting.length} {waiting.length === 1 ? "has" : "have"} no prompt yet: {names(waiting)}</p>}
        {failed.map((i) => <p key={i.id} className="text-error">{i.title} could not be drafted: {i.error}. Draft it again, or unpick it.</p>)}
        {stale.length > 0 && <p className="text-warn">Written before the latest change: {names(stale)}. You can still send {stale.length === 1 ? "it" : "them"}, or open and redraft first.</p>}
      </div>
    </section>
  );
}

/** A card while picking: all of it is the checkbox. */
export function PickCard({ item: i, why }: { item: RoadmapItem; why: string | null }) {
  const { jobs, picked, pick } = useUi();
  const on = !!picked?.includes(i.id);
  if (why) return <div className="rounded-md border border-line bg-white p-2.5 opacity-55"><span className="block font-semibold">{i.title}</span><span className="block text-xs">{why}</span></div>;
  const state = isDrafting(i, jobs) ? "Drafting" : i.handoff ? (i.handoff.stale ? "Written before the latest change" : "Ready") : i.error ? "Could not be drafted" : "Not drafted";
  return (
    <label className={`flex cursor-pointer items-start gap-2 rounded-md border bg-white p-2.5 hover:border-ink ${on ? "border-ink" : "border-line"}`}>
      <input type="checkbox" className="mt-1" checked={on} onChange={() => pick(on ? picked!.filter((id) => id !== i.id) : [...(picked ?? []), i.id])} />
      <span><span className="block font-semibold">{i.title}</span><span className="block text-xs text-muted">{state}</span></span>
    </label>
  );
}

/** What to say to Claude Code, once the items are in its inbox. */
export function Handed() {
  const { handed, setHanded } = useUi();
  if (!handed) return null;
  return <div id="handed" tabIndex={-1} className="outline-none"><Notice tone="brand" onDismiss={() => setHanded(null)}>Sent. Tell Claude Code: <b className="font-semibold">“{handed}”</b></Notice></div>;
}
