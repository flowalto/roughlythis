import { ArrowDown, ArrowUp, GripVertical } from "lucide-react";
import { Fragment, useState } from "react";
import type { Board, Idea } from "../api";
import { useAction, useData, useReview, useUi } from "../state";
import { Button, Page } from "../ui";
import { day, ReviewStatus, SIZES, Why } from "./Review";

export function Ideas({ product }: { product: string }) {
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const review = useReview(product);
  const { act } = useAction(product);
  if (!ideas) return null;
  const open = ideas.filter((i) => i.open && !i.built);
  const yours = open.filter((i) => i.origin === "founder" || i.liked);
  const pms = open.filter((i) => i.origin === "pm" && !i.liked).sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99));
  const aside = ideas.filter((i) => !i.open);
  return (
    <Page title="Ideas" wide actions={!review.running && open.length > 0 && <Button onClick={() => review.start("The founder asked for another look.")}>Look again</Button>}>
      <Entry product={product} />
      <ReviewStatus product={product} />
      {yours.length > 0 && <Table product={product} title="Yours" hint="drag what you care about most to the top" ideas={yours} sortable />}
      {pms.length > 0 && <Table product={product} title="The PM's" ideas={pms} />}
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

function Table({ product, title, hint, ideas, sortable }: { product: string; title: string; hint?: string; ideas: Idea[]; sortable?: boolean }) {
  const board = useData<Board>(product, "get_board").data;
  const { act } = useAction(product);
  const { open, go } = useUi();
  const [dragged, setDragged] = useState<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const move = (id: string, before: string | undefined) => act("move_idea", { id, before: before ?? null });
  const drop = (onto: string) => {
    if (dragged && dragged !== onto) {
      // Dropping further down lands after the row, so it can also reach the end.
      const at = (id: string) => ideas.findIndex((i) => i.id === id);
      const down = at(dragged) < at(onto);
      void move(dragged, down ? ideas[at(onto) + 1]?.id : onto);
    }
    setDragged(null);
    setOver(null);
  };

  return (
    <section className="mb-7">
      <h2 className="mb-2 font-semibold">{title} {hint && <span className="text-[13px] font-normal text-muted">{hint}</span>}</h2>
      <table className="w-full table-fixed border border-line bg-white text-left">
        <colgroup><col className="w-20" /><col className="w-[25%]" /><col /><col className="w-24" /><col className="w-16" /><col className="w-28" /></colgroup>
        <thead className="text-xs text-muted">
          <tr><th className="p-0" />{["Idea", "PM's take", "Size", "Rank", "In the plan"].map((h) => <th key={h} className="px-3 py-1.5 font-medium">{h}</th>)}</tr>
        </thead>
        <tbody>
          {ideas.map((i, n) => {
            const shown = open.ideas === i.id;
            const due = i.milestone !== null && board?.milestones[i.milestone]?.due;
            const toggle = () => go("ideas", shown ? null : i.id);
            return (
              <Fragment key={i.id}>
                <tr
                  draggable={sortable}
                  onDragStart={(e) => { e.dataTransfer.setData("text/plain", i.id); setDragged(i.id); }}
                  onDragEnd={() => { setDragged(null); setOver(null); }}
                  onDragOver={(e) => { if (dragged) { e.preventDefault(); setOver(i.id); } }}
                  onDrop={(e) => { e.preventDefault(); drop(i.id); }}
                  onClick={toggle}
                  className={`cursor-pointer border-t align-top hover:bg-paper ${over === i.id && dragged !== i.id ? "border-t-2 border-brand" : "border-line"} ${dragged === i.id ? "opacity-40" : ""}`}
                >
                  <td className="py-2 pl-2" onClick={(e) => e.stopPropagation()}>
                    {sortable ? (
                      <span className="flex items-center text-muted">
                        <GripVertical size={15} className="cursor-grab" aria-hidden="true" />
                        <button type="button" aria-label={`Move ${i.title} up`} disabled={n === 0} onClick={() => move(i.id, ideas[n - 1].id)} className="p-1 hover:text-ink disabled:opacity-25"><ArrowUp size={13} /></button>
                        <button type="button" aria-label={`Move ${i.title} down`} disabled={n === ideas.length - 1} onClick={() => move(i.id, ideas[n + 2]?.id)} className="p-1 hover:text-ink disabled:opacity-25"><ArrowDown size={13} /></button>
                      </span>
                    ) : <button type="button" onClick={() => act("like_idea", { id: i.id, liked: true })} className="pl-1 text-[13px] text-muted underline hover:text-ink">I like it</button>}
                  </td>
                  <td className="px-3 py-2"><button type="button" aria-expanded={shown} onClick={(e) => { e.stopPropagation(); toggle(); }} className="line-clamp-3 text-left font-semibold">{i.title}</button></td>
                  <td className="px-3 py-2">{i.take ? <span className="line-clamp-6">{i.take}</span> : <span className="text-muted">Not looked at yet</span>}</td>
                  <td className="px-3 py-2">{SIZES[i.size]}</td>
                  <td className="px-3 py-2">{i.rank && <span className={`inline-block min-w-7 rounded-full px-1.5 text-center font-semibold ${i.rank <= 3 ? "bg-brand" : "bg-panel"}`}>{i.rank}</span>}</td>
                  <td className="px-3 py-2">
                    {i.itemId && due ? <button type="button" onClick={(e) => { e.stopPropagation(); go("roadmap", i.itemId); }} className="underline">By {day(due)}</button> : i.judgedAt && "Not now"}
                  </td>
                </tr>
                {shown && <Detail product={product} idea={i} />}
              </Fragment>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

function Detail({ product, idea: i }: { product: string; idea: Idea }) {
  const { act } = useAction(product);
  const ask = useUi((s) => s.ask);
  return (
    <tr className="bg-paper">
      <td />
      <td colSpan={5} className="space-y-3 px-3 pb-4 pt-2">
        {i.original.trim() !== i.title && <p className="whitespace-pre-wrap text-muted">{i.origin === "pm" ? "" : "You wrote: "}{i.original}</p>}
        <Why reasons={i.reasons} against={i.against} />
        <div className="flex gap-2">
          <Button onClick={() => ask({ id: i.id, label: `Ideas / ${i.title}`, focus: null })}>Push back</Button>
          {i.origin === "pm" && i.liked && <Button onClick={() => act("like_idea", { id: i.id, liked: false })}>Hand back to the PM</Button>}
          <Button onClick={() => act("set_idea_open", { id: i.id, open: false })}>Set aside</Button>
        </div>
      </td>
    </tr>
  );
}
