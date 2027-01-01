import { useEffect } from "react";
import type { RoadmapItem, Source } from "../api";
import { isRunning, useAction, useData, useJob, useReview, useUi } from "../state";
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

/** What the PM took off the list since the founder last looked, and why a look failed. */
export function DoneNote({ product }: { product: string }) {
  const items = useData<RoadmapItem[]>(product, "list_roadmap").data ?? [];
  const sources = useData<Source[]>(product, "list_sources").data ?? [];
  const { job, lookAndPlan } = useCheck(product);
  const { act } = useAction(product);
  const done = items.filter((i) => i.builtAt && !i.builtSeen);
  const last = sources.map((s) => s.checkedAt).filter(Boolean).sort().pop();
  if (!done.length && !job.running && !job.error) return null;
  return (
    <div className="mb-5 space-y-2">
      {job.running && <JobStatus job={job} label="Checking GitHub for finished work" />}
      {job.error && (
        <Notice onDismiss={job.dismiss}>
          <p>I couldn't check GitHub for finished work{last ? `. The last time I could was ${when(last)}` : ""}. {job.error}</p>
          <button type="button" className="mt-1 font-medium underline" onClick={() => lookAndPlan()}>Try again</button>
        </Notice>
      )}
      {done.length > 0 && (
        <Notice tone="brand">
          <p className="font-semibold">I took {done.length === 1 ? "this" : `these ${done.length}`} off the list, because {done.length === 1 ? "it is" : "they are"} finished on GitHub.</p>
          <ul className="mt-1.5 space-y-2">
            {done.map((i) => (
              <li key={i.id} className="flex items-start gap-3">
                <p className="min-w-0 flex-1"><b className="font-semibold">{i.title}.</b> {i.builtWhy} <span className="text-muted">({i.builtCommit?.slice(0, 7)})</span></p>
                <Button small aria-label={`${i.title} is not done`} onClick={() => act("set_built", { id: i.id, built: false })}>Not done</Button>
              </li>
            ))}
          </ul>
          <Button className="mt-2.5" onClick={() => act("seen_done", {})}>OK</Button>
        </Notice>
      )}
    </div>
  );
}
