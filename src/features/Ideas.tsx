import { ArrowDown, ArrowUp, GripVertical, X } from "lucide-react";
import { type DragEvent, Fragment, type ReactNode, useCallback, useState } from "react";
import type { Board, Idea, RoadmapItem } from "../api";
import { useAction, useData, useReview, useUi } from "../state";
import { Button, Page } from "../ui";
import { DoneNote, DonePile, useLookAgain } from "./Done";
import { Merging, SameWork } from "./Merge";
import { When } from "./Plan";
import { ReviewStatus, Why } from "./Review";
import { when } from "./Sources";

/** Puts an idea just before another, or just after it. */
type Put = (idea: Idea, onto: Idea, after: boolean) => void;

export function Ideas({ product }: { product: string }) {
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const items = useData<RoadmapItem[]>(product, "list_roadmap").data;
  const board = useData<Board>(product, "get_board").data;
  const review = useReview(product);
  const lookAgain = useLookAgain(product);
  const { act } = useAction(product);
  const go = useUi((s) => s.go);
  if (!ideas || !items || !board) return null;

  const open = ideas.filter((i) => i.open && !i.built);
  // In a milestone or not is what splits them, so an idea is never in two tables.
  const planned = open.filter((i) => i.milestone !== null);
  const waiting = open.filter((i) => i.milestone === null);
  const yours = waiting.filter((i) => i.origin === "founder" || i.liked);
  const pms = waiting.filter((i) => i.origin === "pm" && !i.liked).sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99));
  const aside = ideas.filter((i) => !i.open && !i.mergedInto);

  // Up next has no order of its own. It is the Plan board, read milestone by milestone.
  const place = new Map(items.map((i, n) => [i.id, n]));
  const at = (i: Idea) => place.get(i.itemId ?? "") ?? items.length;
  const next = planned.sort((a, b) => a.milestone! - b.milestone! || at(a) - at(b));
  const reorder: Put = (idea, onto, after) => {
    const following = items.slice(at(onto) + 1).find((i) => i.milestone === onto.milestone && i.id !== idea.itemId);
    void act("place", { id: idea.itemId, milestone: onto.milestone, before: after ? following?.id ?? null : onto.itemId });
  };
  // Out of the plan, an idea is back in the table of whoever it belongs to.
  const home = (i: Idea) => (i.origin === "founder" || i.liked ? "Yours" : "the PM's");
  async function moveOut(i: Idea) {
    if (!(await act("place", { id: i.itemId, milestone: null, before: null }))) return;
    requestAnimationFrame(() => document.getElementById(`idea-${i.id}`)?.focus());
  }
  // Counts the ideas in the other tables too, so they keep their place in this order.
  const care: Put = (idea, onto, after) => {
    const following = ideas.slice(ideas.findIndex((i) => i.id === onto.id) + 1).find((i) => i.id !== idea.id);
    void act("move_idea", { id: idea.id, before: after ? following?.id ?? null : onto.id });
  };

  return (
    <Page title="Ideas" wide actions={!review.running && open.length > 0 && <Button onClick={() => lookAgain("The founder asked for another look.")}>Look again</Button>}>
      <Entry product={product} />
      <DoneNote product={product} />
      <ReviewStatus product={product} />
      {next.length > 0 && (
        <Table
          product={product}
          board={board}
          title="Up next"
          ideas={next}
          put={reorder}
          out={{ to: home, take: moveOut }}
          columns={[
            FROM,
            UPDATED,
            {
              name: "Plan",
              quiet: true,
              fold: true,
              width: "w-22",
              cell: (i) => <button type="button" aria-label={`See plan for ${i.title}`} onClick={(e) => { e.stopPropagation(); go("roadmap", i.itemId); }} className="text-left underline">See plan</button>,
            },
          ]}
        />
      )}
      {yours.length > 0 && <Table product={product} board={board} title="Yours" hint="drag what you care about most to the top" ideas={yours} put={care} columns={[UPDATED, RANK]} />}
      {pms.length > 0 && <Table product={product} board={board} title="The PM's" ideas={pms} columns={[UPDATED, RANK]} />}
      <DonePile items={items} />
      {aside.length > 0 && (
        <details className="mt-8">
          <summary className="cursor-pointer text-muted">Set aside ({aside.length})</summary>
          <ul className="mt-2">
            {aside.map((i) => (
              <li key={i.id} className="flex items-center gap-3 border-t border-line py-2">
                <span className="min-w-0 flex-1 truncate">{i.title}</span>
                <Button onClick={() => act("set_idea_open", { id: i.id, open: true })}>Bring back</Button>
              </li>
            ))}
          </ul>
        </details>
      )}
    </Page>
  );
}

function Entry({ product }: { product: string }) {
  const { act } = useAction(product);
  const review = useReview(product);
  const [text, setText] = useState("");
  async function add() {
    if (!text.trim()) return;
    if (!(await act<string>("add_idea", { original: text }))) return; // the text stays in the box
    setText("");
    void review.start("The founder added an idea.");
  }
  return (
    <form className="mb-5 flex gap-2.5" onSubmit={(e) => { e.preventDefault(); void add(); }}>
      <input
        aria-label="New idea"
        placeholder="Got an idea? Half-formed is fine"
        value={text}
        onChange={(e) => setText(e.target.value)}
        className="min-w-0 flex-1 rounded-lg border border-line bg-white px-3.5 py-2.5"
      />
      <Button primary type="submit" disabled={!text.trim()}>Add</Button>
    </form>
  );
}

/** `quiet` keeps the name for screen readers only. `fold` goes under the title where there is no room. */
type Column = { name: string; width: string; quiet?: boolean; fold?: boolean; cell: (idea: Idea) => ReactNode };
const FROM: Column = { name: "From", width: "w-16", fold: true, cell: (i) => (i.origin === "pm" ? "PM" : "You") };
const UPDATED: Column = {
  name: "Updated",
  width: "w-30",
  fold: true,
  cell: (i) => <time dateTime={i.updatedAt} title={when(i.updatedAt)}>{new Date(i.updatedAt).toLocaleDateString(undefined, { dateStyle: "medium" })}</time>,
};
const RANK: Column = {
  name: "Rank",
  width: "w-16",
  cell: (i) => i.rank && <span className={`inline-block min-w-7 rounded-full px-1.5 text-center font-semibold ${i.rank <= 3 ? "bg-brand" : "bg-panel"}`}>{i.rank}</span>,
};

/** Whether a table has too little room for all its columns, as beside an open conversation. */
function useNarrow() {
  const [narrow, setNarrow] = useState(false);
  const ref = useCallback((table: HTMLTableElement | null) => {
    if (!table) return;
    const seen = new ResizeObserver(([entry]) => setNarrow(entry.contentRect.width < 560));
    seen.observe(table);
    return () => seen.disconnect();
  }, []);
  return [ref, narrow] as const;
}

/**
 * Ideas as rows, under their milestones if they have one. With `put` they can be
 * reordered; without it they are the PM's to back. `out` takes one out of the plan.
 */
function Table({ product, board, title, hint, ideas, columns, put, out }: {
  product: string; board: Board; title: string; hint?: string; ideas: Idea[]; columns: Column[]; put?: Put;
  out?: { to: (idea: Idea) => string; take: (idea: Idea) => void };
}) {
  const { act } = useAction(product);
  const { open, go } = useUi();
  const all = useData<Idea[]>(product, "list_ideas").data ?? [];
  const [ref, narrow] = useNarrow();
  const [dragged, setDragged] = useState<string | null>(null);
  /** Where a drop would land: on a milestone's heading, or before or after a row. */
  const [over, setOver] = useState<string | null>(null);
  const folded = narrow ? columns.filter((c) => c.fold) : [];
  const shownColumns = columns.filter((c) => !folded.includes(c));
  const width = shownColumns.length + (out ? 3 : 2);

  const stop = () => { setDragged(null); setOver(null); };
  const lower = (e: DragEvent) => { const row = e.currentTarget.getBoundingClientRect(); return e.clientY > row.top + row.height / 2; };
  const drop = (onto: Idea, after: boolean) => {
    const from = ideas.findIndex((i) => i.id === dragged);
    const to = ideas.indexOf(onto) + (after ? 1 : 0);
    stop();
    // Back where it was is not a move, and would hold the idea there against the PM.
    if (from < 0 || (ideas[from].milestone === onto.milestone && (to === from || to === from + 1))) return;
    put?.(ideas[from], onto, after);
  };
  // At the edge of a milestone, an arrow goes just past the heading and no further.
  const up = (i: Idea, onto: Idea) => put?.(i, onto, onto.milestone !== i.milestone);
  const down = (i: Idea, onto: Idea) => put?.(i, onto, onto.milestone === i.milestone);

  return (
    <section aria-label={title} className="mb-7">
      <h2 className="mb-2 font-semibold">{title} {hint && <span className="text-[13px] font-normal text-muted">{hint}</span>}</h2>
      <table ref={ref} className="w-full table-fixed border border-line bg-white text-left">
        <thead className="text-xs text-muted">
          <tr>
            {out && <th className="w-9 p-0"><span className="sr-only">Take out</span></th>}
            <th className="w-20 p-0"><span className="sr-only">{put ? "Order" : "Back it"}</span></th>
            <th className="px-3 py-1.5 font-medium">Idea</th>
            {shownColumns.map((c) => <th key={c.name} className={`px-3 py-1.5 font-medium ${c.width}`}>{c.quiet ? <span className="sr-only">{c.name}</span> : c.name}</th>)}
          </tr>
        </thead>
        <tbody>
          {ideas.map((i, n) => {
            const shown = open.ideas === i.id;
            const toggle = () => go("ideas", shown ? null : i.id);
            const heading = i.milestone !== null && i.milestone !== ideas[n - 1]?.milestone;
            const line = dragged === i.id ? "border-line" : over === `before ${i.id}` ? "border-t-2 border-t-brand" : over === `after ${i.id}` ? "border-b-2 border-b-brand border-t-line" : "border-line";
            return (
              <Fragment key={i.id}>
                {heading && (
                  <tr
                    onDragOver={(e) => { if (dragged) { e.preventDefault(); setOver(`into ${i.milestone}`); } }}
                    onDrop={(e) => { e.preventDefault(); drop(i, false); }}
                    className={`border-t ${over === `into ${i.milestone}` ? "border-b-2 border-b-brand border-t-line" : "border-line"}`}
                  >
                    <th colSpan={width} scope="rowgroup" className="bg-panel px-3 py-1.5 font-semibold">{board.milestones.find((m) => m.position === i.milestone)?.title}</th>
                  </tr>
                )}
                <tr
                  draggable={!!put}
                  onDragStart={(e) => { e.dataTransfer.setData("text/plain", i.id); setDragged(i.id); }}
                  onDragEnd={stop}
                  onDragOver={(e) => { if (dragged) { e.preventDefault(); setOver(`${lower(e) ? "after" : "before"} ${i.id}`); } }}
                  onDrop={(e) => { e.preventDefault(); drop(i, lower(e)); }}
                  onClick={toggle}
                  className={`cursor-pointer border-t align-top hover:bg-paper ${line} ${dragged === i.id ? "opacity-40" : ""}`}
                >
                  {out && (
                    <td className="py-2 pl-2" onClick={(e) => e.stopPropagation()}>
                      <button type="button" title={`Take out of the plan, back to ${out.to(i)}`} aria-label={`Take ${i.title} out of the plan, back to ${out.to(i)}`} onClick={() => out.take(i)} className="block p-1 text-muted hover:text-ink"><X size={14} /></button>
                    </td>
                  )}
                  <td className="py-2 pl-2" onClick={(e) => e.stopPropagation()}>
                    {put ? (
                      <span className="flex items-center text-muted">
                        <GripVertical size={15} className="cursor-grab" aria-hidden="true" />
                        {/* Not `disabled`: that would drop the focus of someone moving a row to the end by keyboard. */}
                        <button type="button" aria-label={`Move ${i.title} up`} aria-disabled={n === 0} onClick={() => n > 0 && up(i, ideas[n - 1])} className="p-1 hover:text-ink aria-disabled:opacity-25"><ArrowUp size={13} /></button>
                        <button type="button" aria-label={`Move ${i.title} down`} aria-disabled={n === ideas.length - 1} onClick={() => n < ideas.length - 1 && down(i, ideas[n + 1])} className="p-1 hover:text-ink aria-disabled:opacity-25"><ArrowDown size={13} /></button>
                      </span>
                    ) : <button type="button" onClick={() => act("like_idea", { id: i.id, liked: true })} className="pl-1 text-[13px] text-muted underline hover:text-ink">I like it</button>}
                  </td>
                  <td className="px-3 py-2">
                    <button type="button" id={`idea-${i.id}`} aria-expanded={shown} onClick={(e) => { e.stopPropagation(); toggle(); }} className="text-left font-semibold">{i.title}</button>
                    {!i.take && <p className="text-muted">Not looked at yet</p>}
                    {folded.length > 0 && <p className="text-[13px] text-muted">{folded.map((c, at) => <Fragment key={c.name}>{at > 0 && ", "}{c.cell(i)}</Fragment>)}</p>}
                    <SameWork product={product} idea={i} ideas={all} />
                  </td>
                  {shownColumns.map((c) => <td key={c.name} className="px-3 py-2">{c.cell(i)}</td>)}
                </tr>
                {shown && <Detail product={product} board={board} idea={i} indent={narrow ? 0 : width - shownColumns.length - 1} width={width} />}
              </Fragment>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

function Detail({ product, board, idea: i, indent, width }: { product: string; board: Board; idea: Idea; indent: number; width: number }) {
  const { act } = useAction(product);
  const ask = useUi((s) => s.ask);
  return (
    <tr className="bg-paper">
      {indent > 0 && <td colSpan={indent} />}
      <td colSpan={width - indent} className="space-y-3 px-3 pb-4 pt-2">
        {i.take && <p><b className="font-semibold">PM's take:</b> {i.take}</p>}
        {i.original.trim() !== i.title && <p className="whitespace-pre-wrap text-muted">{i.origin === "pm" ? "" : "You wrote: "}{i.original}</p>}
        <Why reasons={i.reasons} against={i.against} />
        {i.judgedAt && board.milestones.length > 0 && <div><label htmlFor={`when-${i.id}`} className="font-semibold">When</label><When product={product} id={i.id} title={i.title} milestone={i.milestone} board={board} /></div>}
        <Merging product={product} idea={i} />
        <div className="flex flex-wrap gap-2">
          <Button onClick={() => ask({ id: i.id, label: `Ideas / ${i.title}`, focus: null })}>Push back</Button>
          {i.origin === "pm" && !i.liked && i.milestone !== null && <Button onClick={() => act("like_idea", { id: i.id, liked: true })}>I like it</Button>}
          {i.origin === "pm" && i.liked && <Button onClick={() => act("like_idea", { id: i.id, liked: false })}>Hand back to the PM</Button>}
          <Button onClick={() => act("set_idea_open", { id: i.id, open: false })}>Set aside</Button>
        </div>
      </td>
    </tr>
  );
}
