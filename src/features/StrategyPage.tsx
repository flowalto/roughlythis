import { useState } from "react";
import type { Priority, PriorityDraft, Strategy } from "../api";
import { useAction, useData, useJob } from "../state";
import { Badge, Button, JobStatus, Page, Section } from "../ui";

const FIELDS: { key: keyof PriorityDraft; label: string }[] = [
  { key: "title", label: "What we should be better at" },
  { key: "beneficiary", label: "Who benefits" },
  { key: "test", label: "How we would know" },
  { key: "tradeoff", label: "What comes second" },
];
const EMPTY: PriorityDraft = { title: "", beneficiary: "", test: "", tradeoff: "", rationale: "" };

export function StrategyPage({ product }: { product: string }) {
  const strategy = useData<Strategy>(product, "get_strategy").data;
  const { act } = useAction(product);
  const job = useJob(product, `strategy:${product}`);
  const [adding, setAdding] = useState(false);
  if (!strategy) return null;
  const approved = strategy.priorities.filter((p) => p.status === "approved");
  const proposed = strategy.priorities.filter((p) => p.status === "proposed");

  return (
    <Page
      title="Strategy"
      actions={
        <>
          <Button onClick={() => setAdding(true)}>Add a priority</Button>
          <Button primary={!strategy.priorities.length} disabled={job.running} onClick={() => job.run("propose_strategy", {})}>Suggest priorities</Button>
        </>
      }
    >
      <JobStatus job={job} label="Working on priorities" />
      {strategy.description && <p className="mt-3 text-base">{strategy.description}</p>}
      <Section title="Approved priorities" aside={approved.length > 5 && <Badge tone="amber">More than five. Which would you drop?</Badge>}>
        {!approved.length && !adding && <p className="text-muted">Nothing approved yet. Until you approve a priority, the PM treats direction as provisional.</p>}
        <div className="space-y-3">
          {adding && (
            <Editor
              draft={EMPTY}
              save="Approve"
              onCancel={() => setAdding(false)}
              onSave={async (draft) => {
                if (await act("add_priority", { draft })) setAdding(false);
              }}
            />
          )}
          {approved.map((p) => <PriorityCard key={p.id} product={product} priority={p} />)}
        </div>
      </Section>
      {proposed.length > 0 && (
        <Section title="Suggested by the PM">
          <div className="space-y-3">{proposed.map((p) => <PriorityCard key={p.id} product={product} priority={p} />)}</div>
        </Section>
      )}
    </Page>
  );
}

function PriorityCard({ product, priority: p }: { product: string; priority: Priority }) {
  const { act } = useAction(product);
  const [editing, setEditing] = useState(false);
  const approved = p.status === "approved";
  const decide = (approve: boolean, edited?: PriorityDraft) => act("decide_priority", { id: p.id, revision: p.revision, approve, edited: edited ?? null });
  if (editing) {
    return (
      <Editor
        draft={p}
        save={approved ? "Save" : "Approve this wording"}
        onCancel={() => setEditing(false)}
        onSave={async (draft) => {
          if (await decide(true, draft)) setEditing(false);
        }}
      />
    );
  }
  return (
    <article className={`rounded-lg border bg-white p-4 ${approved ? "border-pine/40" : "border-dashed border-line"}`}>
      <h4 className="text-[15px] font-semibold">{p.title}</h4>
      <dl className="mt-2 grid grid-cols-[9rem_1fr] gap-x-3 gap-y-1">
        {FIELDS.slice(1).map(({ key, label }) => p[key] && (
          <div key={key} className="contents"><dt className="text-muted">{label}</dt><dd>{p[key]}</dd></div>
        ))}
        {!approved && p.rationale && <div className="contents"><dt className="text-muted">Why the PM thinks so</dt><dd>{p.rationale}</dd></div>}
      </dl>
      <div className="mt-3 flex gap-2">
        {!approved && <Button primary onClick={() => decide(true)}>Approve</Button>}
        <Button onClick={() => setEditing(true)}>Edit</Button>
        <Button onClick={() => decide(false)}>{approved ? "Remove" : "Dismiss"}</Button>
      </div>
    </article>
  );
}

function Editor({ draft, save, onSave, onCancel }: { draft: PriorityDraft; save: string; onSave: (d: PriorityDraft) => void; onCancel: () => void }) {
  const [value, setValue] = useState<PriorityDraft>({ ...EMPTY, ...Object.fromEntries(FIELDS.map(({ key }) => [key, draft[key]])) });
  return (
    <form
      className="space-y-2.5 rounded-lg border border-pine/40 bg-white p-4"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(value);
      }}
    >
      {FIELDS.map(({ key, label }, i) => (
        <label key={key} className="block">
          <span className="mb-1 block text-[13px] text-muted">{label}</span>
          <input autoFocus={i === 0} required={i === 0} value={value[key]} onChange={(e) => setValue({ ...value, [key]: e.target.value })} className="w-full rounded-md border border-line p-2" />
        </label>
      ))}
      <div className="flex gap-2"><Button primary type="submit">{save}</Button><Button onClick={onCancel}>Cancel</Button></div>
    </form>
  );
}
