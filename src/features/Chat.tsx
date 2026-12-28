import { PanelRightClose } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Change, Correction, Idea, Knowledge, Message, Target } from "../api";
import { useAction, useData, useJob, useUi } from "../state";
import { Area, Button, JobStatus, Prose } from "../ui";

export function Chat({ product }: { product: string }) {
  const { target: selected, toggleChat, aim } = useUi();
  const target: Target = selected ?? { id: product, label: "Whole product", focus: null };
  // Frames are chosen in the flow itself; other parts are picked with "Ask".
  const part = target.focus && target.focus.kind !== "frame" ? target.label.split(" / ").at(-1) : null;
  return (
    <aside aria-label="PM conversation" className="flex w-90 shrink-0 flex-col border-l border-line bg-panel">
      <header className="flex items-center justify-between gap-2 border-b border-line px-4 py-3">
        <div className="min-w-0">
          <h2 className="font-semibold">PM</h2>
          <p className="truncate text-[13px] text-muted" title={target.label}>About: {target.label}</p>
        </div>
        <button type="button" aria-label="Hide conversation" title="Hide conversation" onClick={toggleChat} className="rounded p-1 hover:bg-paper"><PanelRightClose size={16} /></button>
      </header>
      {part && (
        <div className="flex items-start gap-2 border-b border-line bg-brand-soft px-4 py-2 text-[13px] text-link">
          <p className="line-clamp-2 min-w-0 flex-1">Asking about the {target.focus!.kind}: {part}</p>
          <button type="button" className="font-medium underline" onClick={() => aim({ ...target, focus: null, label: target.label.split(" / ").slice(0, -1).join(" / ") })}>Clear</button>
        </div>
      )}
      {/* Keyed by record: each one has its own conversation, draft and reply. */}
      <Conversation key={target.id} product={product} target={target} />
    </aside>
  );
}

function Conversation({ product, target }: { product: string; target: Target }) {
  const messages = useData<Message[]>(product, "list_messages", { target: target.id }).data ?? [];
  const job = useJob(product, `chat:${product}:${target.id}`);
  const reassess = useJob(product, `idea:${target.id}`);
  const [text, setText] = useState("");
  const end = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLFormElement>(null);
  const asked = useUi((s) => s.asked);
  useEffect(() => {
    if (asked) box.current?.querySelector("textarea")?.focus();
  }, [asked]);
  useEffect(() => {
    // Not returned: newer WebViews give back a promise, which React would take for a cleanup.
    void end.current?.scrollIntoView({ block: "end" });
  }, [messages.length, job.running]);

  async function send() {
    const message = text.trim();
    if (!message || job.running) return;
    setText("");
    // The target is captured here, so a reply belongs to this record wherever you go next.
    const lookAgain = await job.run<boolean>("send_message", { target, message });
    if (lookAgain) await reassess.run("investigate_idea", { id: target.id, because: message });
  }

  return (
    <>
      <div className="flex-1 space-y-4 overflow-y-auto p-4">
        {!messages.length && !job.running && <p className="text-muted">Ask a question, or say what is wrong here and the PM will fix it.</p>}
        {messages.map((m) => (
          <div key={m.id} className={m.role === "user" ? "ml-6 rounded-lg bg-white p-3" : ""}>
            {m.role === "user" ? <p className="whitespace-pre-wrap">{m.content}</p> : <Prose>{m.content}</Prose>}
            {m.change?.map((c, i) => <ChangeNote key={i} product={product} target={target.id} change={c} />)}
          </div>
        ))}
        <JobStatus job={job} label="Thinking" />
        <div ref={end} />
      </div>
      <form
        ref={box}
        className="border-t border-line p-3"
        onSubmit={(e) => {
          e.preventDefault();
          void send();
        }}
      >
        <Area
          rows={3}
          aria-label={`Message about ${target.label}`}
          placeholder="You missed the point…"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <div className="mt-2 flex justify-end"><Button primary type="submit" disabled={!text.trim() || job.running}>Send</Button></div>
      </form>
    </>
  );
}

/** What a reply changed, with Undo while that change is still the current one. */
function ChangeNote({ product, target, change }: { product: string; target: string; change: Change }) {
  const { act } = useAction(product);
  const known = useData<Knowledge>(product, "get_knowledge").data;
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  if (change.type === "frames") return <p className="mt-2 rounded-md bg-brand-soft px-3 py-2 text-[13px] text-link">Redrew {change.keys.length === 1 ? "one frame" : `${change.keys.length} frames`}. The others are unchanged.</p>;

  let undo: (() => unknown) | undefined;
  if (change.type === "correction") {
    const live = known?.corrections.some((c: Correction) => c.id === change.correctionId);
    if (live) undo = () => act("undo_correction", { id: change.correctionId });
  } else {
    const idea = ideas?.find((i) => i.id === target);
    if (idea && change.before && idea.problem === change.value) undo = () => act("set_idea_problem", { id: idea.id, revision: idea.revision, problem: change.before });
  }
  return (
    <div className="mt-2 rounded-md bg-brand-soft px-3 py-2 text-[13px]">
      <p className="font-medium text-link">{change.type === "correction" ? `Changed ${change.field}` : "Changed the problem"}</p>
      <p className="text-muted line-through">{change.type === "correction" ? change.observed : change.before}</p>
      <p>{change.value}</p>
      {undo ? <button type="button" className="mt-1 font-medium text-link underline" onClick={undo}>Undo</button> : <p className="mt-1 text-muted">Undone or since replaced</p>}
    </div>
  );
}
