import { ArrowLeft, Check, Copy, Inbox, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import type { Board, Frame, Idea, Progress, RoadmapItem } from "../api";
import { useAction, useData, useJob, useReview, useUi } from "../state";
import { Area, Button, JobStatus, Notice, Page, Section } from "../ui";
import { FrameView, pins } from "./FrameView";
import { FolderNote, progress, Sent, useSend } from "./Inbox";
import { DoneNote, useLookAgain } from "./Done";
import { Merging } from "./Merge";
import { Handed, PickButton, PickCard, Picked, unpickable } from "./Picking";
import { ReviewStatus, SIZES, Why } from "./Review";

export function Plan({ product }: { product: string }) {
  const items = useData<RoadmapItem[]>(product, "list_roadmap").data;
  const board = useData<Board>(product, "get_board").data;
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const open = useUi((s) => s.open.roadmap);
  if (!items || !board || !ideas) return null;
  const item = items.find((i) => i.id === open && i.kind === "build");
  if (item) return <Item key={item.id} product={product} item={item} board={board} idea={ideas.find((i) => i.id === item.ideaId)} />;
  return <Milestones product={product} items={items} board={board} ideas={ideas} />;
}

function Milestones({ product, items, board, ideas }: { product: string; items: RoadmapItem[]; board: Board; ideas: Idea[] }) {
  const { act } = useAction(product);
  const review = useReview(product);
  const lookAgain = useLookAgain(product);
  const [dragged, setDragged] = useState<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const { picked, pick } = useUi();
  const picking = picked !== null;
  // The agent moves its work around outside the app, so this is looked at again.
  const sent = useData<Record<string, Progress>>(product, "list_inbox", {}, 5000).data ?? {};
  const canPick = (i: RoadmapItem) => i.kind === "build" && !unpickable(i, sent[i.id]);
  const order = (i: RoadmapItem) => i.milestone ?? Infinity;
  // `items` is in order within each milestone. Not now comes last.
  const chosen = items.filter((i) => picked?.includes(i.id) && canPick(i)).sort((a, b) => (order(a) === order(b) ? 0 : order(a) - order(b)));
  const card = (i: RoadmapItem) =>
    picking && i.kind === "build" ? <PickCard item={i} why={unpickable(i, sent[i.id])} /> : <Card product={product} item={i} sent={sent[i.id]} fixed={picking} />;
  // Ideas that were never planned have no item yet; placing one gives it one.
  const unplanned = ideas.filter((i) => i.open && i.judgedAt && !i.itemId);
  const done = items.filter((i) => i.builtAt).sort((a, b) => b.builtAt!.localeCompare(a.builtAt!));
  const place = (milestone: number | null, before: string | null) => {
    if (dragged && dragged !== before) void act("place", { id: dragged, milestone, before });
    setDragged(null);
    setOver(null);
  };
  const zone = (name: string, milestone: number | null, before: string | null) => ({
    onDragOver: (e: React.DragEvent) => { if (dragged) { e.preventDefault(); e.stopPropagation(); setOver(name); } },
    onDrop: (e: React.DragEvent) => { e.preventDefault(); e.stopPropagation(); place(milestone, before); },
  });
  const drag = (id: string) => picking ? {} : ({
    draggable: true,
    onDragStart: (e: React.DragEvent) => { e.dataTransfer.setData("text/plain", id); setDragged(id); },
    onDragEnd: () => { setDragged(null); setOver(null); },
  });
  const n = board.milestones.length;

  return (
    <Page
      title={board.headline || "Plan"}
      wide
      actions={!picking && (
        <>
          {items.some(canPick) && <PickButton />}
          {!review.running && n > 0 && <Button onClick={() => lookAgain("The founder asked you to plan again around what they moved.")}>Plan again</Button>}
        </>
      )}
    >
      <div className="mb-4 space-y-2 empty:hidden">
        <Handed />
        <FolderNote product={product} />
      </div>
      <DoneNote product={product} />
      <ReviewStatus product={product} />
      {picking && <Picked product={product} items={chosen} />}
      {n > 0 && (
        <div className="grid items-start gap-3" style={{ gridTemplateColumns: `repeat(${n}, minmax(0, 1fr)) minmax(0, ${n === 1 ? 0.5 : 0.65}fr)` }}>
          {board.milestones.map((m) => {
            const mine = items.filter((i) => i.milestone === m.position && !i.builtAt);
            const open = mine.filter(canPick).map((i) => i.id);
            return (
              <section key={m.position} aria-label={m.title} {...zone(`m${m.position}`, m.position, null)} className={`rounded-lg bg-panel p-3 ${over === `m${m.position}` ? "outline-2 outline-brand" : ""}`}>
                <h2 className="font-semibold">{m.title}</h2>
                <p className="mb-2.5 text-[13px]"><b className="font-semibold">Proof:</b> {m.proof}</p>
                {picking && open.length > 0 && <Button aria-label={`Pick all in ${m.title}`} className="mb-2" onClick={() => pick([...new Set([...picked, ...open])])}>Pick all</Button>}
                <div className="space-y-2">
                  {mine.map((i) => (
                    <div key={i.id} {...drag(i.id)} {...zone(i.id, m.position, i.id)} className={over === i.id && dragged !== i.id ? "border-t-2 border-brand" : ""}>
                      {card(i)}
                    </div>
                  ))}
                  {!mine.length && done.some((i) => i.milestone === m.position) && <p className="text-muted">All done.</p>}
                </div>
              </section>
            );
          })}
          <section aria-label="Not now" {...zone("later", null, null)} className={`rounded-lg bg-panel p-3 ${over === "later" ? "outline-2 outline-brand" : ""}`}>
            <h2 className="mb-2.5 font-semibold">Not now</h2>
            <div className="space-y-2">
              {items.filter((i) => i.milestone === null && !i.builtAt).map((i) => <div key={i.id} {...drag(i.id)}>{card(i)}</div>)}
              {unplanned.map((i) => <Waiting key={i.id} product={product} idea={i} board={board} drag={drag(i.id)} />)}
            </div>
          </section>
        </div>
      )}
      {done.length > 0 && (
        <details className="mt-6">
          <summary className="cursor-pointer text-muted">Done ({done.length})</summary>
          <div className="mt-2 grid grid-cols-3 items-start gap-2">{done.map((i) => <Card key={i.id} product={product} item={i} />)}</div>
        </details>
      )}
    </Page>
  );
}

function Waiting({ product, idea, board, drag }: { product: string; idea: Idea; board: Board; drag: object }) {
  const go = useUi((s) => s.go);
  return (
    <div {...drag} className="rounded-md border border-line bg-white p-2.5">
      <button type="button" onClick={() => go("ideas", idea.id)} className="text-left">{idea.title}</button>
      <When product={product} id={idea.id} title={idea.title} milestone={null} board={board} />
    </div>
  );
}

/** When something happens, for a keyboard or a plan too tall to drag across. */
export function When({ product, id, title, milestone, board }: { product: string; id: string; title: string; milestone: number | null; board: Board }) {
  const { act } = useAction(product);
  const name = `when-${id}`;
  async function choose(value: string) {
    await act("place", { id, milestone: value === "" ? null : Number(value), before: null });
    // On Ideas this can move the idea to another table, taking the focused menu with it.
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) document.getElementById(name)?.focus();
    });
  }
  return (
    <select
      id={name}
      aria-label={`When to do ${title}`}
      value={milestone ?? ""}
      onChange={(e) => choose(e.target.value)}
      className="mt-1 block max-w-full rounded border border-line bg-white px-1.5 py-1 text-[13px]"
    >
      <option value="">Not now</option>
      {board.milestones.map((m) => <option key={m.position} value={m.position}>{m.title}</option>)}
    </select>
  );
}

/** The frame that says most about an item: the first that shows something new. */
const face = (frames: Frame[]) => frames.find((f) => f.kind === "proposed") ?? frames[0];

/** `fixed` while picking, when a founder task's own checkbox would read as a pick. */
function Card({ product, item: i, sent, fixed }: { product: string; item: RoadmapItem; sent?: Progress; fixed?: boolean }) {
  const go = useUi((s) => s.go);
  const { act } = useAction(product);
  if (i.kind === "founder") {
    return (
      <div className={`rounded-md border border-dashed border-muted/50 p-2.5 ${i.builtAt ? "opacity-55" : ""}`}>
        <label className="flex items-start gap-2 font-semibold">
          <input type="checkbox" className="mt-1" disabled={fixed} checked={!!i.builtAt} onChange={(e) => act("set_built", { id: i.id, built: e.target.checked })} />
          {i.title}
        </label>
        <p className="mt-0.5 text-[13px] text-muted"><b className="text-ink">You.</b> {i.note}</p>
      </div>
    );
  }
  const frame = face(i.frames);
  const about = i.builtAt ? "Built" : [SIZES[i.size], i.frames.length > 0 && (i.frames.length === 1 ? "1 screen" : `${i.frames.length} screens`), i.pinned && "you put it here"].filter(Boolean).join(", ");
  return (
    <button type="button" onClick={() => go("roadmap", i.id)} className={`block w-full overflow-hidden rounded-md border border-line bg-white p-2.5 text-left hover:border-ink ${i.builtAt ? "opacity-55" : ""}`}>
      <span className="block font-semibold">{i.title}</span>
      <span className="block text-xs text-muted">{about}</span>
      {i.builtWhy && <span className="mt-1 block text-[13px]">{i.builtWhy}</span>}
      {sent && !i.builtAt && <span className="mt-1 block text-xs font-medium">{progress(sent)}</span>}
      {i.needsReview && !i.builtAt && <span className="mt-1 block text-xs font-medium text-warn">Something changed. Still right?</span>}
      {frame && !i.builtAt && <span aria-hidden="true" className="mt-1.5 block h-24 overflow-hidden rounded border border-line"><FrameView frame={frame} scale={0.36} /></span>}
    </button>
  );
}

function Item({ product, item, board, idea }: { product: string; item: RoadmapItem; board: Board; idea?: Idea }) {
  const { go, aim, ask } = useUi();
  const { act } = useAction(product);
  const job = useJob(product, `plan:${item.id}`);
  const [frame, setFrame] = useState<string | null>(null);
  const drawn = item.planStatus === "ready" || !!item.story;
  const target = (f?: Frame) => ({ id: item.id, label: `Plan / ${item.title}${f ? ` / ${f.name}` : ""}`, focus: f ? { kind: "frame" as const, key: f.key } : null });

  // A new item has nothing to show yet, so drafting starts by itself. A failed
  // draft does not: that needs a deliberate retry.
  useEffect(() => {
    if (item.planStatus === "none" && !item.builtAt && !job.running) void job.run("plan_roadmap_item", { id: item.id });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item.id]);
  useEffect(() => aim(target()), [aim, item.id, item.title]);
  // Whatever opened this page is gone, and the keyboard with it.
  useEffect(() => {
    if (document.activeElement === document.body) document.getElementById("to-plan")?.focus();
  }, []);

  return (
    <Page
      title={item.title}
      wide
      actions={
        <>
          <Button id="to-plan" onClick={() => go("roadmap", null)}><ArrowLeft size={14} /> Plan</Button>
          {!item.builtAt && <Button disabled={job.running} onClick={() => job.run("plan_roadmap_item", { id: item.id })}>{drawn ? "Redraft" : "Draft it"}</Button>}
          <Button onClick={() => act("set_built", { id: item.id, built: !item.builtAt })}>{item.builtAt ? "Not built after all" : "It's built"}</Button>
        </>
      }
    >
      <div className="-mt-3 mb-4 flex flex-wrap items-center gap-x-3 gap-y-1 text-muted">
        {item.story && <p>“{item.story}”</p>}
        <span>{SIZES[item.size]}</span>
        {!item.builtAt && <When product={product} id={item.id} title={item.title} milestone={item.milestone} board={board} />}
        {item.pinned && !item.builtAt && <button type="button" className="text-[13px] underline" onClick={() => act("unpin", { id: item.id })}>Let the PM decide when</button>}
      </div>
      <div className="space-y-2">
        {item.builtWhy && <p>{item.builtWhy}</p>}
        <JobStatus job={job} label="Drawing it up" />
        {item.error && !job.error && !job.running && <Notice tone="error">{item.error}</Notice>}
        {item.needsReview && !item.builtAt && (
          <Notice>
            <p>Something changed since this was planned. Redraft it, or keep it if it still fits.</p>
            <details><summary className="cursor-pointer">What changed</summary><p className="mt-1">{item.needsReview}</p></details>
            <button type="button" className="mt-1 font-medium underline" onClick={() => act("clear_review", { id: item.id })}>The plan still stands</button>
          </Notice>
        )}
      </div>
      {item.frames.length > 0 && (
        <div className="mt-5 grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-x-5 gap-y-6">
          {item.frames.map((f, n) => (
            <figure key={f.key}>
              <figcaption className="mb-1.5 font-semibold">{n + 1}. {f.name}{f.kind === "existing" && <span className="font-normal text-muted"> (today)</span>}</figcaption>
              <button type="button" aria-label={`Enlarge ${f.name}`} onClick={() => setFrame(f.key)} className="block rounded-lg hover:outline-2 hover:outline-ink"><FrameView frame={f} scale={0.395} /></button>
              <p className="mt-1.5 max-w-[300px] text-[13px] text-muted">{f.goal}</p>
            </figure>
          ))}
        </div>
      )}
      {drawn && (
        <div className="mt-6 grid grid-cols-2 gap-8 border-t border-line pt-4">
          <div>
            <h3 className="mb-1 font-semibold">What gets built</h3>
            <ul className="list-disc pl-4.5">{item.builds.map((b, i) => <li key={i}>{b}</li>)}</ul>
          </div>
          <div>
            <h3 className="mb-1 font-semibold">The bet</h3>
            {item.workedIf && <p><b className="font-semibold">Worked if</b> {item.workedIf}</p>}
            {item.stopIf && <p><b className="font-semibold">Stop if</b> {item.stopIf}</p>}
          </div>
        </div>
      )}
      {idea && <More title="Why this?"><Why reasons={idea.reasons} against={idea.against} /><Merging product={product} idea={idea} /></More>}
      {drawn && (item.files.length > 0 || item.risk) && (
        <More title="Under the hood">
          {item.files.length > 0 && <p><b className="font-semibold">Touches</b> <span className="font-mono text-[13px]">{item.files.join(", ")}</span></p>}
          {item.risk && <p><b className="font-semibold">Risk</b> {item.risk}</p>}
        </More>
      )}
      {item.handoff && <Handoff key={item.handoff.id} product={product} item={item} handoff={item.handoff} />}
      {frame && <Enlarged frames={item.frames} current={frame} onGo={setFrame} onClose={() => setFrame(null)} onAsk={(f) => { setFrame(null); ask(target(f)); }} />}
    </Page>
  );
}

const More = ({ title, children }: { title: string; children: ReactNode }) => (
  <details className="mt-4 border-t border-line pt-3"><summary className="cursor-pointer font-semibold">{title}</summary><div className="mt-2 space-y-1">{children}</div></details>
);

function Enlarged({ frames, current, onGo, onClose, onAsk }: { frames: Frame[]; current: string; onGo: (key: string) => void; onClose: () => void; onAsk: (frame: Frame) => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  const at = frames.findIndex((f) => f.key === current);
  const frame = frames[at];
  if (!frame) return null;
  const notes = pins(frame.elements);
  return (
    <dialog
      ref={dialog}
      aria-label={frame.name}
      onClose={onClose}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft" && at > 0) onGo(frames[at - 1].key);
        if (e.key === "ArrowRight" && at < frames.length - 1) onGo(frames[at + 1].key);
      }}
      className="m-auto max-h-[94vh] overflow-auto rounded-xl bg-paper p-5 text-ink backdrop:bg-ink/60"
    >
      <div className="mb-3 flex items-center gap-2">
        <h2 className="flex-1 text-lg font-semibold">{at + 1}. {frame.name}</h2>
        <Button onClick={() => onAsk(frame)}>Change this</Button>
        <Button disabled={at === 0} onClick={() => onGo(frames[at - 1].key)}>Back</Button>
        <Button disabled={at === frames.length - 1} onClick={() => onGo(frames[at + 1].key)}>Next</Button>
        <button type="button" aria-label="Close" onClick={() => dialog.current?.close()} className="p-1.5"><X size={18} /></button>
      </div>
      <FrameView frame={frame} scale={1.15} onGo={onGo} />
      <p className="mt-3">{frame.goal}</p>
      {notes.length > 0 && (
        <ol className="mt-2 flex flex-wrap gap-x-6 gap-y-1.5">
          {notes.map((t, i) => <li key={i} className="flex items-center gap-2"><span className="grid size-6 place-items-center rounded-full bg-brand text-[13px] font-bold">{i + 1}</span>{t}</li>)}
        </ol>
      )}
    </dialog>
  );
}

function Handoff({ product, item, handoff }: { product: string; item: RoadmapItem; handoff: NonNullable<RoadmapItem["handoff"]> }) {
  const { act } = useAction(product);
  const { setJob } = useUi();
  const leave = useSend(product);
  const [text, setText] = useState(handoff.prompt);
  const [copied, setCopied] = useState(false);
  const [sending, setSending] = useState(false);
  const edited = text !== handoff.prompt;
  // The agent moves its work around outside the app, so this one is looked at again.
  const sent = useData<Record<string, Progress>>(product, "list_inbox", {}, 5000).data?.[item.id];

  async function send() {
    setSending(true);
    await leave([{ item, prompt: text }]);
    setSending(false);
  }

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
    <Section
      title="Prompt for your coding agent"
      aside={
        <div className="flex gap-2">
          {edited && <Button onClick={() => setText(handoff.prompt)}>Discard edits</Button>}
          {edited && <Button onClick={() => act("edit_prompt", { id: item.id, revision: item.revision, prompt: text })}>Save edits</Button>}
          <Button disabled={!text.trim()} onClick={copy}>{copied ? <Check size={15} /> : <Copy size={15} />} {copied ? "Copied" : "Copy prompt"}</Button>
          <Button primary disabled={!text.trim() || sending} onClick={send}><Inbox size={15} /> {sending ? "Sending" : sent ? "Send again" : "Send to Claude Code"}</Button>
        </div>
      }
    >
      <div className="mb-2 space-y-2 empty:hidden">
        <FolderNote product={product} />
        {sent && <Sent product={product} item={item} sent={sent} />}
      </div>
      {handoff.stale && <div className="mb-2"><Notice>This was written before the latest change. Redraft before using it.</Notice></div>}
      <Area rows={10} aria-label="Prompt" value={text} onChange={(e) => setText(e.target.value)} className="font-mono text-[13px] leading-relaxed" />
    </Section>
  );
}
