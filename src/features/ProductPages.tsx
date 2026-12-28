import { useEffect, useState } from "react";
import type { Correction, Feature, Journey, Knowledge, Screen, SourceRef } from "../api";
import { useAction, useData, useUi } from "../state";
import { Badge, Button, Notice, Page, Section } from "../ui";

const TABS = ["Overview", "Features", "User Journeys", "User Interface"] as const;
type Tab = (typeof TABS)[number];

export function ProductPages({ product }: { product: string }) {
  const known = useData<Knowledge>(product, "get_knowledge").data;
  const { open, go, aim } = useUi();
  const selected = open.product ?? null;
  const [tab, setTab] = useState<Tab>(() => tabOf(selected) ?? "User Interface");
  // The conversation follows the record on screen, however it was opened.
  const shown = tab === tabOf(selected) ? [...(known?.features ?? []), ...(known?.screens ?? []), ...(known?.journeys ?? [])].find((r) => r.id === selected) : undefined;
  const id = shown?.id;
  const name = shown?.name;
  useEffect(() => aim(id ? { id, label: `Product / ${name}`, focus: null } : null), [aim, id, name]);
  if (!known) return null;
  const empty = !known.features.length && !known.screens.length;

  function select(id: string) {
    if (id !== selected) go("product", id);
    setTab(tabOf(id) ?? tab);
  }

  return (
    <Page title="Product">
      {empty ? (
        <div className="space-y-3">
          <p className="text-muted">Nothing is known about this product yet. Connect a source and scan it.</p>
          <Button primary onClick={() => go("sources")}>Go to Sources</Button>
        </div>
      ) : (
        <>
          <div role="tablist" className="mb-5 flex gap-1 border-b border-line">
            {TABS.map((t) => (
              <button
                key={t}
                role="tab"
                type="button"
                aria-selected={tab === t}
                onClick={() => setTab(t)}
                className={`-mb-px border-b-2 px-3 py-2 ${tab === t ? "border-brand font-semibold" : "border-transparent text-muted hover:text-ink"}`}
              >
                {t}
              </button>
            ))}
          </div>
          {tab === "Overview" && <Overview known={known} onSelect={select} />}
          {tab === "Features" && (
            <Split list={<Tree items={known.features} selected={selected} onSelect={select} />}>
              {find(known.features, selected, (f) => <FeatureDetail product={product} known={known} feature={f} onSelect={select} />)}
            </Split>
          )}
          {tab === "User Journeys" && (
            <Split list={<Tree items={known.journeys.map((j) => ({ ...j, parentId: null }))} selected={selected} onSelect={select} />}>
              {find(known.journeys, selected, (j) => <JourneyDetail product={product} known={known} journey={j} onSelect={select} />)}
            </Split>
          )}
          {tab === "User Interface" && (
            <Split list={<Tree items={known.screens} selected={selected} onSelect={select} />}>
              {find(known.screens, selected, (s) => <ScreenDetail product={product} known={known} screen={s} onSelect={select} />)}
            </Split>
          )}
        </>
      )}
    </Page>
  );
}

type Select = (id: string) => void;

const tabOf = (id: string | null): Tab | null =>
  id?.startsWith("fea_") ? "Features" : id?.startsWith("scr_") ? "User Interface" : id?.startsWith("jou_") ? "User Journeys" : null;

function find<T extends { id: string }>(items: T[], id: string | null, render: (item: T) => React.ReactNode) {
  const item = items.find((i) => i.id === id);
  return item ? render(item) : <p className="text-muted">Select an item to see what is known about it and correct anything that is wrong.</p>;
}

function Split({ list, children }: { list: React.ReactNode; children: React.ReactNode }) {
  return <div className="grid grid-cols-[15rem_1fr] gap-7">{list}<div className="min-w-0">{children}</div></div>;
}

function Tree({ items, selected, onSelect, parent = null }: { items: { id: string; parentId: string | null; name: string }[]; selected: string | null; onSelect: Select; parent?: string | null }) {
  const ids = new Set(items.map((i) => i.id));
  // A child whose parent was retired still has to be reachable.
  const level = items.filter((i) => (parent ? i.parentId === parent : !i.parentId || !ids.has(i.parentId)));
  if (!level.length) return null;
  return (
    <ul className={parent ? "ml-3 border-l border-line pl-1.5" : ""}>
      {level.map((item) => (
        <li key={item.id}>
          <button
            type="button"
            aria-current={selected === item.id ? "true" : undefined}
            onClick={() => onSelect(item.id)}
            className={`w-full rounded px-2 py-1 text-left ${selected === item.id ? "bg-brand-soft font-medium text-link" : "hover:bg-panel"}`}
          >
            {item.name}
          </button>
          <Tree items={items} selected={selected} onSelect={onSelect} parent={item.id} />
        </li>
      ))}
    </ul>
  );
}

function Overview({ known, onSelect }: { known: Knowledge; onSelect: Select }) {
  const conflicts = known.corrections.filter((c) => c.conflict);
  const names = new Map([...known.features, ...known.screens, ...known.journeys].map((r) => [r.id, r.name]));
  return (
    <div>
      <p className="text-base leading-relaxed">{known.overview}</p>
      <p className="mt-3 text-muted">{known.features.length} features, {known.screens.length} screens and {known.journeys.length} journeys.</p>
      {conflicts.length > 0 && (
        <Section title="Your corrections that the source now contradicts">
          <div className="space-y-2">
            {conflicts.map((c) => (
              <Notice key={c.id}>
                <button type="button" className="font-semibold underline" onClick={() => onSelect(c.recordId)}>{names.get(c.recordId)}</button>: {c.conflict}
              </Notice>
            ))}
          </div>
        </Section>
      )}
    </div>
  );
}

/** A field the founder may correct. Shows what the scan said underneath. */
function Correctable({ product, record, field, label, value, corrections }: { product: string; record: string; field: string; label: string; value: string; corrections: Correction[] }) {
  const { act } = useAction(product);
  const [draft, setDraft] = useState<string | null>(null);
  const correction = corrections.find((c) => c.recordId === record && c.field === field);
  return (
    <div className="grid grid-cols-[7rem_1fr] gap-3 py-1.5">
      <div className="text-muted">{label}</div>
      {draft === null ? (
        <div>
          <span>{value || "Unknown"}</span>{" "}
          <button type="button" className="text-[13px] text-link underline" onClick={() => setDraft(value)}>Correct</button>
          {correction && (
            <div className="mt-1.5 space-y-1.5">
              <p className="text-[13px] text-muted">
                <Badge tone="brand">Your correction</Badge> The scan said: {correction.observed || "nothing"}{" "}
                <button type="button" className="text-link underline" onClick={() => act("undo_correction", { id: correction.id })}>Undo</button>
              </p>
              {correction.conflict && <Notice>{correction.conflict}</Notice>}
            </div>
          )}
        </div>
      ) : (
        <form
          className="flex gap-2"
          onSubmit={async (e) => {
            e.preventDefault();
            if (draft === value || (await act("correct_record", { record, field, value: draft }))) setDraft(null);
          }}
        >
          <input autoFocus aria-label={label} value={draft} onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setDraft(null)} className="min-w-0 flex-1 rounded-md border border-line bg-white px-2 py-1" />
          <Button primary type="submit">Save</Button>
          <Button onClick={() => setDraft(null)}>Cancel</Button>
        </form>
      )}
    </div>
  );
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return <div className="grid grid-cols-[7rem_1fr] gap-3 py-1.5"><div className="text-muted">{label}</div><div>{children || "Unknown"}</div></div>;
}

function Refs({ refs }: { refs: SourceRef[] }) {
  return (
    <Section title="Supporting files">
      {refs.length ? (
        <ul className="space-y-0.5 font-mono text-xs">{refs.map((r) => <li key={r.path + r.symbol}>{r.path}{r.symbol && <span className="text-muted"> {r.symbol}</span>}</li>)}</ul>
      ) : <p className="text-muted">None recorded.</p>}
    </Section>
  );
}

function Links({ title, items, onSelect }: { title: string; items: { id: string; name: string }[]; onSelect: Select }) {
  if (!items.length) return null;
  return (
    <Section title={title}>
      <div className="flex flex-wrap gap-1.5">
        {items.map((i) => <button key={i.id} type="button" onClick={() => onSelect(i.id)} className="rounded-md bg-panel px-2 py-1 text-link underline">{i.name}</button>)}
      </div>
    </Section>
  );
}

type Detail<K extends string, T> = { product: string; known: Knowledge; onSelect: Select } & Record<K, T>;

function FeatureDetail({ product, known, feature: f, onSelect }: Detail<"feature", Feature>) {
  const edit = { product, record: f.id, corrections: known.corrections };
  return (
    <article>
      <h2 className="mb-3 text-lg font-semibold">{f.name}</h2>
      <Correctable {...edit} field="purpose" label="Purpose" value={f.purpose} />
      <Correctable {...edit} field="audience" label="For" value={f.audience} />
      <Fact label="What it does">{f.behaviour}</Fact>
      <Fact label="Availability">{f.availability}</Fact>
      <Links title="Screens" items={known.screens.filter((s) => s.featureIds.includes(f.id))} onSelect={onSelect} />
      <Refs refs={f.refs} />
    </article>
  );
}

function ScreenDetail({ product, known, screen: s, onSelect }: Detail<"screen", Screen>) {
  const edit = { product, record: s.id, corrections: known.corrections };
  return (
    <article>
      <h2 className="mb-3 text-lg font-semibold">{s.name}</h2>
      <Correctable {...edit} field="purpose" label="Purpose" value={s.purpose} />
      <Correctable {...edit} field="audience" label="For" value={s.audience} />
      <Fact label="Reached from">{s.reachedFrom}</Fact>
      {s.route && <Fact label="Route"><code className="text-xs">{s.route}</code></Fact>}
      <Section title="On this screen">
        {s.elements.length ? (
          <table className="w-full text-left">
            <tbody>
              {s.elements.map((e, i) => (
                <tr key={i} className="border-t border-line align-top">
                  <td className="w-24 py-1.5 pr-3 text-muted">{e.kind}</td>
                  <td className="py-1.5 pr-3 font-medium">{e.label} {e.required && <Badge tone="warn">Required</Badge>}</td>
                  <td className="py-1.5 text-muted">{e.detail}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : <p className="text-muted">No controls recorded.</p>}
      </Section>
      <Links title="Related features" items={known.features.filter((f) => s.featureIds.includes(f.id))} onSelect={onSelect} />
      <Links title="Journeys through here" items={known.journeys.filter((j) => j.steps.some((x) => x.screenId === s.id))} onSelect={onSelect} />
      <Refs refs={s.refs} />
    </article>
  );
}

function JourneyDetail({ product, known, journey: j, onSelect }: Detail<"journey", Journey>) {
  const edit = { product, record: j.id, corrections: known.corrections };
  const names = new Map(known.screens.map((s) => [s.id, s.name]));
  return (
    <article>
      <h2 className="mb-3 text-lg font-semibold">{j.name}</h2>
      <Correctable {...edit} field="actor" label="Who" value={j.actor} />
      <Correctable {...edit} field="goal" label="Goal" value={j.goal} />
      <Fact label="Starts when">{j.trigger}</Fact>
      <Section title="Steps">
        <ol className="space-y-2.5">
          {j.steps.map((step, i) => (
            <li key={i} className="grid grid-cols-[1.75rem_1fr] rounded-md bg-white p-3">
              <span className="font-semibold text-link">{i + 1}</span>
              <div>
                <p className="font-medium">{step.action}</p>
                <p className="text-muted">{step.result}</p>
                {step.screenId && names.has(step.screenId) && (
                  <button type="button" className="mt-0.5 text-[13px] text-link underline" onClick={() => onSelect(step.screenId!)}>{names.get(step.screenId)}</button>
                )}
              </div>
            </li>
          ))}
        </ol>
      </Section>
      <Section title="How it ends"><Fact label="Success">{j.success}</Fact><Fact label="If it fails">{j.recovery}</Fact></Section>
      <Refs refs={j.refs} />
    </article>
  );
}
