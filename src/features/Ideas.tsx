import { ArrowDown, ArrowUp, GripVertical } from "lucide-react";
import { Fragment, type ReactNode, useState } from "react";
import type { Board, Idea, RoadmapItem } from "../api";
import { useAction, useData, useReview, useUi } from "../state";
import { Button, Page } from "../ui";
import { DoneNote, DonePile, useLookAgain } from "./Done";
import { Merging, SameWork } from "./Merge";
import { When } from "./Plan";
import { ReviewStatus, SIZES, Why } from "./Review";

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
    const following = items.slice(at(onto) + 1).find((i) => i.milestone === onto.milestone);
    void act("place", { id: idea.itemId, milestone: onto.milestone, before: after ? following?.id ?? null : onto.itemId });
  };
  // Out of the plan, an idea is back in the table of whoever it belongs to.
  const home = (i: Idea) => (i.origin === "founder" || i.liked ? "Yours" : "the PM's");
  async function moveOut(i: Idea) {
    await act("place", { id: i.itemId, milestone: null, before: null });
    requestAnimationFrame(() => document.getElementById(`idea-${i.id}`)?.focus());
  }
  // Counts the ideas in the other tables too, so they keep their place in this order.
  const care: Put = (idea, onto, after) => {
    const following = ideas[ideas.findIndex((i) => i.id === onto.id) + 1];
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
          hint="rough order, when we get to it"
          ideas={next}
          put={reorder}
          columns={[
            FROM,
            TAKE,
            SIZE,
            {
              name: "In the plan",
              width: "w-32",
              cell: (i) => (
                <>
                  <button type="button" onClick={(e) => { e.stopPropagation(); go("roadmap", i.itemId); }} className="text-left underline">
                    {board.milestones.find((m) => m.position === i.milestone)?.title}
                  </button>
                  <Button small aria-label={`Move ${i.title} back to ${home(i)}`} onClick={(e) => { e.stopPropagation(); void moveOut(i); }} className="mt-1.5">Back to {home(i)}</Button>
                </>
              ),
            },
          ]}
        />
      )}
      {yours.length > 0 && <Table product={product} board={board} title="Yours" hint="drag what you care about most to the top" ideas={yours} put={care} columns={[TAKE, SIZE, RANK]} />}
      {pms.length > 0 && <Table product={product} board={board} title="The PM's" ideas={pms} columns={[TAKE, SIZE, RANK]} />}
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

type Column = { name: string; width?: string; cell: (idea: Idea) => ReactNode };
const FROM: Column = { name: "From", width: "w-14", cell: (i) => (i.origin === "pm" ? "PM" : "You") };
const TAKE: Column = { name: "PM's take", cell: (i) => (i.take ? <span className="line-clamp-6">{i.take}</span> : <span className="text-muted">Not looked at yet</span>) };
const SIZE: Column = { name: "Size", width: "w-22", cell: (i) => SIZES[i.size] };
const RANK: Column = {
  name: "Rank",
  width: "w-16",
  cell: (i) => i.rank && <span className={`inline-block min-w-7 rounded-full px-1.5 text-center font-semibold ${i.rank <= 3 ? "bg-brand" : "bg-panel"}`}>{i.rank}</span>,
};

/** Ideas as rows. With `put` they can be reordered; without it they are the PM's to back. */
function Table({ product, board, title, hint, ideas, columns, put }: { product: string; board: Board; title: string; hint?: string; ideas: Idea[]; columns: Column[]; put?: Put }) {
  const { act } = useAction(product);
  const { open, go } = useUi();
  const all = useData<Idea[]>(product, "list_ideas").data ?? [];
  const [dragged, setDragged] = useState<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const drop = (onto: number) => {
    const from = ideas.findIndex((i) => i.id === dragged);
    // Dropping further down lands after the row, so it can also reach the end.
    if (from >= 0 && from !== onto) put?.(ideas[from], ideas[onto], from < onto);
    setDragged(null);
    setOver(null);
  };

  return (
    <section aria-label={title} className="mb-7">
      <h2 className="mb-2 font-semibold">{title} {hint && <span className="text-[13px] font-normal text-muted">{hint}</span>}</h2>
      <table className="w-full table-fixed border border-line bg-white text-left">
        <colgroup><col className="w-20" /><col className="w-[25%]" />{columns.map((c) => <col key={c.name} className={c.width} />)}</colgroup>
        <thead className="text-xs text-muted">
          <tr><th className="p-0" />{["Idea", ...columns.map((c) => c.name)].map((h) => <th key={h} className="px-3 py-1.5 font-medium">{h}</th>)}</tr>
        </thead>
        <tbody>
          {ideas.map((i, n) => {
            const shown = open.ideas === i.id;
            const toggle = () => go("ideas", shown ? null : i.id);
            return (
              <Fragment key={i.id}>
                <tr
                  draggable={!!put}
                  onDragStart={(e) => { e.dataTransfer.setData("text/plain", i.id); setDragged(i.id); }}
                  onDragEnd={() => { setDragged(null); setOver(null); }}
                  onDragOver={(e) => { if (dragged) { e.preventDefault(); setOver(i.id); } }}
                  onDrop={(e) => { e.preventDefault(); drop(n); }}
                  onClick={toggle}
                  className={`cursor-pointer border-t align-top hover:bg-paper ${over === i.id && dragged !== i.id ? "border-t-2 border-brand" : "border-line"} ${dragged === i.id ? "opacity-40" : ""}`}
                >
                  <td className="py-2 pl-2" onClick={(e) => e.stopPropagation()}>
                    {put ? (
                      <span className="flex items-center text-muted">
                        <GripVertical size={15} className="cursor-grab" aria-hidden="true" />
                        {/* Not `disabled`: that would drop the focus of someone moving a row to the end by keyboard. */}
                        <button type="button" aria-label={`Move ${i.title} up`} aria-disabled={n === 0} onClick={() => n > 0 && put(i, ideas[n - 1], false)} className="p-1 hover:text-ink aria-disabled:opacity-25"><ArrowUp size={13} /></button>
                        <button type="button" aria-label={`Move ${i.title} down`} aria-disabled={n === ideas.length - 1} onClick={() => n < ideas.length - 1 && put(i, ideas[n + 1], true)} className="p-1 hover:text-ink aria-disabled:opacity-25"><ArrowDown size={13} /></button>
                      </span>
                    ) : <button type="button" onClick={() => act("like_idea", { id: i.id, liked: true })} className="pl-1 text-[13px] text-muted underline hover:text-ink">I like it</button>}
                  </td>
                  <td className="px-3 py-2"><button type="button" id={`idea-${i.id}`} aria-expanded={shown} onClick={(e) => { e.stopPropagation(); toggle(); }} className="line-clamp-3 text-left font-semibold">{i.title}</button><SameWork product={product} idea={i} ideas={all} /></td>
                  {columns.map((c) => <td key={c.name} className="px-3 py-2">{c.cell(i)}</td>)}
                </tr>
                {shown && <Detail product={product} board={board} idea={i} width={columns.length + 1} />}
              </Fragment>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

function Detail({ product, board, idea: i, width }: { product: string; board: Board; idea: Idea; width: number }) {
  const { act } = useAction(product);
  const ask = useUi((s) => s.ask);
  return (
    <tr className="bg-paper">
      <td />
      <td colSpan={width} className="space-y-3 px-3 pb-4 pt-2">
        {i.original.trim() !== i.title && <p className="whitespace-pre-wrap text-muted">{i.origin === "pm" ? "" : "You wrote: "}{i.original}</p>}
        <Why reasons={i.reasons} against={i.against} />
        {i.judgedAt && board.milestones.length > 0 && <When product={product} id={i.id} title={i.title} milestone={i.milestone} board={board} />}
        <Merging product={product} idea={i} />
        <div className="flex gap-2">
          <Button onClick={() => ask({ id: i.id, label: `Ideas / ${i.title}`, focus: null })}>Push back</Button>
          {i.origin === "pm" && !i.liked && i.milestone !== null && <Button onClick={() => act("like_idea", { id: i.id, liked: true })}>I like it</Button>}
          {i.origin === "pm" && i.liked && <Button onClick={() => act("like_idea", { id: i.id, liked: false })}>Hand back to the PM</Button>}
          <Button onClick={() => act("set_idea_open", { id: i.id, open: false })}>Set aside</Button>
        </div>
      </td>
    </tr>
  );
}
