import { useEffect, useState } from "react";
import type { RoadmapItem, Source } from "../api";
import { isRunning, useData, useJob, useReview, useUi } from "../state";
import { Button, JobStatus, Notice } from "../ui";
import { when } from "./Sources";

/** Between two looks at GitHub that nobody asked for. */
const EVERY = 10 * 60 * 1000;
const tried = new Map<string, number>();

/** Looks on GitHub for finished work and takes it off the list. If anything went, the plan has a hole in it, so the PM looks at it again. */
function useCheck(product: string) {
  const job = useJob(product, `check:${product}`);
  const review = useReview(product);
  const look = async () => {
    tried.set(product, Date.now());
    return (await job.run<string[]>("check_done", {})) ?? [];
  };
  return {
    job,
    look,
    lookAndPlan: async () => {
      const done = await look();
      if (done.length) void review.start(`These turned out to be finished: ${done.join(", ")}.`);
    },
  };
}

/** The regular look: on opening a product, on coming back to the window, and while it stays open. One that comes up too soon or while the PM is busy is dropped. */
export function useDoneCheck(product: string) {
  const { lookAndPlan } = useCheck(product);
  useEffect(() => {
    const look = () => {
      const { jobs } = useUi.getState();
      const busy = [`check:${product}`, `scan:${product}`, `review:${product}`].some((key) => isRunning(jobs[key]));
      if (!busy && Date.now() - (tried.get(product) ?? 0) >= EVERY) void lookAndPlan();
    };
    look();
    const timer = setInterval(look, 60_000);
    window.addEventListener("focus", look);
    return () => { clearInterval(timer); window.removeEventListener("focus", look); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [product]);
}

/** Another look at everything, which starts with what is finished. */
export function useLookAgain(product: string) {
  const { look } = useCheck(product);
  const review = useReview(product);
  return async (because: string) => {
    const done = await look();
    await review.start([because, done.length && `These turned out to be finished: ${done.join(", ")}.`].filter(Boolean).join("\n"));
  };
}

/** How a look at GitHub is going, and why one failed. What it found is in Done. */
export function DoneNote({ product }: { product: string }) {
  const sources = useData<Source[]>(product, "list_sources").data ?? [];
  const { job, lookAndPlan } = useCheck(product);
  const last = sources.map((s) => s.checkedAt).filter(Boolean).sort().pop();
  if (!job.running && !job.error) return null;
  return (
    <div className="mb-5">
      {job.running && <JobStatus job={job} label="Checking GitHub for finished work" />}
      {job.error && (
        <Notice onDismiss={job.dismiss}>
          <p>I couldn't check GitHub for finished work{last ? `. The last time I could was ${when(last)}` : ""}. {job.error}</p>
          <button type="button" className="mt-1 font-medium underline" onClick={() => lookAndPlan()}>Try again</button>
        </Notice>
      )}
    </div>
  );
}

/** How many finished items are in view before asking for the rest. */
const NEWEST = 5;

function day(iso: string) {
  const at = new Date(iso);
  const ago = (days: number) => { const d = new Date(); d.setDate(d.getDate() - days); return d.toDateString(); };
  if (at.toDateString() === ago(0)) return "Today";
  if (at.toDateString() === ago(1)) return "Yesterday";
  return at.toLocaleDateString(undefined, { dateStyle: "medium" });
}

/** Finished work, newest first. Nothing here waits for an answer: a comment is for when something is wrong. */
export function DonePile({ items }: { items: RoadmapItem[] }) {
  const { ask, go } = useUi();
  const [all, setAll] = useState(false);
  const done = items.filter((i) => i.kind === "build" && i.builtAt).sort((a, b) => b.builtAt!.localeCompare(a.builtAt!));
  if (!done.length) return null;
  const showAll = () => {
    setAll(true);
    // The button goes away, so the keyboard carries on at the first one it revealed.
    requestAnimationFrame(() => document.getElementById(`done-${done[NEWEST].id}`)?.focus());
  };
  return (
    <section aria-label="Done" className="mb-7">
      <h2 className="mb-2 font-semibold">Done ({done.length})</h2>
      <ul className="border border-line bg-white">
        {(all ? done : done.slice(0, NEWEST)).map((i) => (
          <li key={i.id} className="flex items-start gap-3 border-t border-line px-3 py-2 first:border-t-0">
            <div className="min-w-0 flex-1">
              <button type="button" id={`done-${i.id}`} onClick={() => go("roadmap", i.id)} className="text-left font-semibold hover:underline">{i.title}</button>
              {i.builtWhy && <p>{i.builtWhy}</p>}
            </div>
            <span className="shrink-0 text-muted">{day(i.builtAt!)}</span>
            <Button small aria-label={`Comment on ${i.title}`} onClick={() => ask({ id: i.id, label: `Plan / ${i.title}`, focus: null })}>Comment</Button>
          </li>
        ))}
      </ul>
      {!all && done.length > NEWEST && <Button className="mt-2" onClick={showAll}>Show all {done.length}</Button>}
    </section>
  );
}
