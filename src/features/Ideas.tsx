import { Check, Circle, Loader2 } from "lucide-react";
import { useState } from "react";
import type { Call, Idea, Knowledge, Strategy } from "../api";
import { useAction, useData, useJob, useStartJob, useUi } from "../state";
import { Area, Badge, Button, Page } from "../ui";
import { IdeaDetail } from "./IdeaDetail";

export const CALLS: Record<Call, string> = { pursue: "Pursue", narrow: "Narrow", test: "Test first", defer: "Defer", decline: "Decline" };
export const callTone = (call: Call) => (call === "pursue" || call === "narrow" ? "brand" : call === "test" ? "warn" : "plain");

type Group = "waiting" | "investigating" | "inbox" | "decided" | "parked" | "rejected";
const GROUPS: { group: Group; label: string }[] = [
  { group: "waiting", label: "Waiting for you" },
  { group: "investigating", label: "Investigating" },
  { group: "inbox", label: "Not investigated" },
  { group: "decided", label: "Decided" },
  { group: "parked", label: "Parked" },
  { group: "rejected", label: "Rejected" },
];

function groupOf(idea: Idea): Group {
  if (idea.status !== "recommended") return idea.status;
  const undecided = idea.recommendations.some((r) => r.status === "open" && !r.founderCall);
  return undecided || idea.needsReview ? "waiting" : "decided";
}

export function Ideas({ product }: { product: string }) {
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const open = useUi((s) => s.open.ideas);
  // Held here so that opening an idea and coming back keeps the filter.
  const [filter, setFilter] = useState<Group | null>(null);
  if (!ideas) return null;
  const idea = ideas.find((i) => i.id === open);
  return idea ? <IdeaDetail key={idea.id} product={product} idea={idea} /> : <List product={product} ideas={ideas} filter={filter} setFilter={setFilter} />;
}

function List({ product, ideas, filter, setFilter }: { product: string; ideas: Idea[]; filter: Group | null; setFilter: (group: Group | null) => void }) {
  const shown = filter ? ideas.filter((i) => groupOf(i) === filter) : ideas;
  const tabs = GROUPS.map((g) => ({ ...g, count: ideas.filter((i) => groupOf(i) === g.group).length })).filter((g) => g.count > 0);

  return (
    <Page title="Ideas" wide>
      <Foundation product={product} />
      <Entry product={product} />
      {ideas.length > 0 && (
        <>
          <div className="mb-2 flex flex-wrap gap-1" role="group" aria-label="Filter ideas">
            {[{ group: null, label: "All", count: ideas.length }, ...tabs].map((t) => (
              <button
                key={t.label}
                type="button"
                aria-pressed={filter === t.group}
                onClick={() => setFilter(t.group)}
                className={`rounded-md px-2.5 py-1 text-[13px] ${filter === t.group ? "bg-brand-soft font-semibold text-link" : "text-muted hover:bg-panel"}`}
              >
                {t.label} {t.count}
              </button>
            ))}
          </div>
          <table className="w-full table-fixed border-t border-line text-left">
            <thead className="text-[13px] text-muted">
              <tr>
                <th className="w-[33%] py-2 pr-4 font-medium">Idea</th>
                <th className="py-2 pr-4 font-medium">What the PM thinks</th>
                <th className="w-[19%] py-2 pr-4 font-medium">Your decision</th>
                <th className="w-[11%] py-2 font-medium">Looked at</th>
              </tr>
            </thead>
            <tbody>{shown.map((i) => <Row key={i.id} product={product} idea={i} />)}</tbody>
          </table>
        </>
      )}
    </Page>
  );
}

function Row({ product, idea }: { product: string; idea: Idea }) {
  const go = useUi((s) => s.go);
  // A queued idea is not marked as under way yet, but its job already is.
  const job = useJob(product, `idea:${idea.id}`);
  const strategy = useData<Strategy>(product, "get_strategy").data;
  const live = idea.recommendations.filter((r) => r.status !== "rejected");
  const lead = live[0];
  const priority = strategy?.priorities.find((p) => p.id === lead?.priorityId);
  return (
    <tr onClick={() => go("ideas", idea.id)} className="cursor-pointer border-t border-line align-top hover:bg-panel/60">
      <td className="py-3 pr-4">
        {/* Until the PM names it, the title is only a cut-off copy of what was typed. */}
        <button type="button" className={`text-left font-semibold ${idea.verdict ? "" : "line-clamp-3"}`} onClick={() => go("ideas", idea.id)}>{idea.verdict ? idea.title : idea.original}</button>
        {idea.verdict && idea.original !== idea.title &&<p className="mt-0.5 line-clamp-2 text-[13px] text-muted">{idea.original}</p>}
      </td>
      <td className="py-3 pr-4">
        {job.running || idea.status === "investigating" ? (
          <p className="flex items-start gap-2 text-link"><Loader2 size={14} className="mt-1 shrink-0 animate-spin" /><span className="line-clamp-2 min-w-0 break-words">{job.step || "Investigating"}</span></p>
        ) : idea.verdict ? (
          <>
            <p className="line-clamp-3">{idea.verdict}</p>
            <p className="mt-1.5 flex flex-wrap items-center gap-1.5 text-[13px] text-muted">
              {lead ? <Badge tone={callTone(lead.call)}>{CALLS[lead.call]}</Badge> : <Badge>No action</Badge>}
              {live.length > 1 && <span>and {live.length - 1} more</span>}
              {idea.confidence && <span>{idea.confidence} confidence</span>}
              {priority && <span className="min-w-0 truncate" title={priority.title}>for “{priority.title}”</span>}
            </p>
          </>
        ) : idea.error ? <Badge tone="error">Did not finish</Badge> : <span className="text-muted">Not looked at yet</span>}
      </td>
      <td className="py-3 pr-4"><Decision idea={idea} /></td>
      <td className="py-3 text-[13px] text-muted">{idea.investigatedAt && new Date(idea.investigatedAt).toLocaleDateString(undefined, { month: "short", day: "numeric" })}</td>
    </tr>
  );
}

function Decision({ idea }: { idea: Idea }) {
  const count = (test: (r: Idea["recommendations"][number]) => boolean) => idea.recommendations.filter(test).length;
  const planned = count((r) => r.status === "accepted");
  const overruled = idea.recommendations.filter((r) => r.status === "open" && r.founderCall);
  const waiting = count((r) => r.status === "open" && !r.founderCall);
  const rejected = count((r) => r.status === "rejected");
  return (
    <div className="flex flex-col items-start gap-1">
      {idea.needsReview && <Badge tone="warn">Product changed, look again</Badge>}
      {planned > 0 && <Badge tone="brand">{planned > 1 ? `${planned} on roadmap` : "On roadmap"}</Badge>}
      {overruled.map((r) => <Badge key={r.id} tone="brand">You said {CALLS[r.founderCall!].toLowerCase()}</Badge>)}
      {rejected > 0 && <Badge>{rejected > 1 ? `${rejected} rejected` : "Rejected"}</Badge>}
      {idea.status === "recommended" && waiting > 0 && <span className="text-[13px]">{waiting > 1 ? `${waiting} to decide` : "To decide"}</span>}
    </div>
  );
}

function Entry({ product }: { product: string }) {
  const { act } = useAction(product);
  const start = useStartJob(product);
  const setJob = useUi((s) => s.setJob);
  const [text, setText] = useState("");

  async function save(investigate: boolean) {
    const id = await act<string>("add_idea", { original: text });
    if (!id) return; // the text stays in the box
    setText("");
    // Stays on the list: several ideas can be dropped in and left to run.
    if (investigate) void start(`idea:${id}`, "investigate_idea", { id });
  }

  return (
    <form
      className="mb-7 rounded-lg border border-line bg-white focus-within:border-link"
      onSubmit={(e) => {
        e.preventDefault();
        void save(true);
      }}
    >
      <Area
        rows={3}
        aria-label="New idea"
        placeholder="What are customers asking for, what is bothering you, or what are you wondering about?"
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setJob(`action:${product}`, null);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && text.trim()) void save(true);
        }}
        className="resize-none border-0 bg-transparent text-[15px] outline-none"
      />
      <div className="flex items-center justify-between gap-3 px-2.5 pb-2.5">
        <p className="text-[13px] text-muted">The PM checks what already exists before recommending anything.</p>
        <div className="flex gap-2">
          <Button disabled={!text.trim()} onClick={() => save(false)}>Save for later</Button>
          <Button primary type="submit" disabled={!text.trim()}>Investigate</Button>
        </div>
      </div>
    </form>
  );
}

/** The least the PM needs to give advice worth having. Guides, never blocks. */
function Foundation({ product }: { product: string }) {
  const go = useUi((s) => s.go);
  const strategy = useData<Strategy>(product, "get_strategy").data;
  const known = useData<Knowledge>(product, "get_knowledge").data;
  if (!strategy || !known) return null;
  const steps = [
    { done: known.features.length > 0 || !!strategy.description, label: "Show the PM your product", action: "Connect a folder", view: "sources" as const },
    { done: strategy.priorities.some((p) => p.status === "approved"), label: "Approve at least one priority", action: "Set priorities", view: "strategy" as const },
  ];
  if (steps.every((s) => s.done)) return null;
  return (
    <section className="mb-5 rounded-lg bg-brand-soft px-4 py-3">
      <h2 className="font-semibold">Advice will be generic until the PM knows a little more</h2>
      <ul className="mt-2 space-y-1.5">
        {steps.map((s) => (
          <li key={s.view} className="flex items-center gap-2">
            {s.done ? <Check size={15} className="text-link" /> : <Circle size={15} className="text-muted" />}
            <span className={s.done ? "text-muted line-through" : ""}>{s.label}</span>
            {!s.done && <button type="button" className="font-medium text-link underline" onClick={() => go(s.view)}>{s.action}</button>}
          </li>
        ))}
      </ul>
    </section>
  );
}
