import { useEffect } from "react";
import type { Board, Idea, Knowledge, Reason, Source } from "../api";
import { useData, useReview, useUi } from "../state";
import { Button, JobStatus } from "../ui";

export const SIZES = { "": "", quick: "Quick", evening: "Evening", weekend: "Weekend" } as const;

/**
 * Where the PM's look at everything has got to. The first one starts by itself once
 * there is a product to look at, and only ever once: after a failure the founder
 * decides whether to go again.
 */
export function ReviewStatus({ product }: { product: string }) {
  const review = useReview(product);
  const go = useUi((s) => s.go);
  const board = useData<Board>(product, "get_board").data;
  const known = useData<Knowledge>(product, "get_knowledge").data;
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const sources = useData<Source[]>(product, "list_sources").data;
  const ready = !!board && !!known && !!ideas && !!sources;
  const scanned = !!known?.features.length;
  const linked = !!sources?.some((s) => s.repo);
  const first = ready && scanned && linked && !board.reviewedAt;

  useEffect(() => {
    const mark = `first-review:${product}`;
    if (!first || review.running || localStorage.getItem(mark)) return;
    localStorage.setItem(mark, "1");
    void review.start("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, product]);

  if (!ready) return null;
  if (review.running) return <div className="mb-5"><JobStatus job={review} label="The PM is working on the plan" /></div>;
  if (scanned && !linked) {
    return <p className="mb-5 flex items-center gap-3 rounded-md bg-brand-soft px-3 py-2">I need this product on GitHub to see what is finished and plan the rest. <Button onClick={() => go("sources")}>Connect GitHub</Button></p>;
  }
  const waiting = ideas.filter((i) => i.open && !i.built && !i.judgedAt).length;
  const again = review.error || first || (board.reviewedAt && waiting > 0);
  if (!again && scanned) return null;
  return (
    <div className="mb-5 space-y-2">
      <JobStatus job={review} label="" />
      {!scanned ? (
        <p className="flex items-center gap-3 rounded-md bg-brand-soft px-3 py-2">Show me your product and I'll come back with a plan. <Button onClick={() => go("sources")}>Connect it</Button></p>
      ) : (
        <p className="flex items-center gap-3 rounded-md bg-brand-soft px-3 py-2">
          {first ? "I haven't laid out a plan yet." : waiting ? `${waiting} ${waiting === 1 ? "idea" : "ideas"} I haven't looked at yet.` : "The plan below is from before that."}
          <Button primary onClick={() => review.start("")}>{first ? "Plan it" : waiting ? "Look at the rest" : "Try again"}</Button>
        </p>
      )}
    </div>
  );
}

export function Why({ reasons, against }: { reasons: Reason[]; against: string }) {
  return (
    <dl className="grid grid-cols-[5.5rem_1fr] gap-y-1">
      {reasons.map((r, i) => <div key={i} className="contents"><dt className="text-[13px] text-muted">{r.basis}</dt><dd>{r.text}</dd></div>)}
      {against && <div className="contents"><dt className="text-[13px] text-muted">against</dt><dd>{against}</dd></div>}
    </dl>
  );
}
