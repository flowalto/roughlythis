import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import type { Idea, IdeaStatus, Knowledge, Recommendation, Strategy } from "../api";
import { useAction, useData, useJob, useStartJob, useUi } from "../state";
import { Area, Badge, Button, JobStatus, Notice, Page, Prose, Section } from "../ui";

const COLUMNS: { status: IdeaStatus; label: string }[] = [
  { status: "inbox", label: "Inbox" },
  { status: "investigating", label: "Investigating" },
  { status: "recommended", label: "Recommended" },
  { status: "parked", label: "Parked" },
  { status: "rejected", label: "Rejected" },
];

export function Ideas({ product }: { product: string }) {
  const ideas = useData<Idea[]>(product, "list_ideas").data;
  const open = useUi((s) => s.open.ideas);
  if (!ideas) return null;
  const idea = ideas.find((i) => i.id === open);
  return idea ? <IdeaDetail key={idea.id} product={product} idea={idea} /> : <Board product={product} ideas={ideas} />;
}

function Board({ product, ideas }: { product: string; ideas: Idea[] }) {
  const { act } = useAction(product);
  const { go, setJob } = useUi();
  const [text, setText] = useState("");
  const start = useStartJob(product);

  async function save(investigate: boolean) {
    const id = await act<string>("add_idea", { original: text });
    if (!id) return; // the text stays in the box
    setText("");
    if (!investigate) return;
    void start(`idea:${id}`, "investigate_idea", { id });
    go("ideas", id);
  }

  return (
    <Page title="Ideas">
      <form
        className="mb-6"
        onSubmit={(e) => {
          e.preventDefault();
          void save(true);
        }}
      >
        <Area
          rows={2}
          aria-label="New idea"
          placeholder="A problem, request or question, in your own words"
          value={text}
          onChange={(e) => { setText(e.target.value); setJob(`action:${product}`, null); }}
        />
        <div className="mt-2 flex gap-2">
          <Button primary type="submit" disabled={!text.trim()}>Investigate</Button>
          <Button disabled={!text.trim()} onClick={() => save(false)}>Save for later</Button>
        </div>
      </form>
      <div className="grid grid-cols-5 gap-3">
        {COLUMNS.map(({ status, label }) => {
          const cards = ideas.filter((i) => i.status === status);
          return (
            <section key={status} aria-label={label} className="min-w-0">
              <h2 className="mb-2 text-[13px] font-semibold text-muted">{label} {cards.length > 0 && cards.length}</h2>
              <div className="space-y-2">
                {cards.map((i) => (
                  <button key={i.id} type="button" onClick={() => go("ideas", i.id)} className="block w-full rounded-lg border border-line bg-white p-3 text-left hover:border-pine">
                    <span className="block font-medium">{i.title}</span>
                    {i.verdict && <span className="mt-1 line-clamp-4 block text-[13px] text-muted">{i.verdict}</span>}
                    <span className="mt-2 flex flex-wrap gap-1">
                      <Badge>{i.origin === "pm" ? "PM" : "You"}</Badge>
                      {i.needsReview && <Badge tone="amber">Review</Badge>}
                      {i.error && <Badge tone="brick">Did not finish</Badge>}
                    </span>
                  </button>
                ))}
              </div>
            </section>
          );
        })}
      </div>
    </Page>
  );
}

function IdeaDetail({ product, idea }: { product: string; idea: Idea }) {
  const { go, aim } = useUi();
  const { act } = useAction(product);
  const job = useJob(product, `idea:${idea.id}`);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => aim({ id: idea.id, label: `Ideas / ${idea.title}`, frameKey: null }), [aim, idea.id, idea.title]);
  const investigated = !!idea.verdict;
  const busy = job.running || idea.status === "investigating";

  return (
    <Page
      title={idea.title}
      actions={
        <>
          <Button onClick={() => go("ideas", null)}><ArrowLeft size={14} /> All ideas</Button>
          <select
            aria-label="Column"
            value={idea.status}
            onChange={(e) => act("move_idea", { id: idea.id, status: e.target.value, index: 0 })}
            className="rounded-md border border-line bg-white px-2 py-1.5 text-[13px]"
          >
            {COLUMNS.map((c) => <option key={c.status} value={c.status} disabled={c.status === "investigating"}>{c.label}</option>)}
          </select>
          <Button primary={!investigated} disabled={busy} onClick={() => job.run("investigate_idea", { id: idea.id })}>{investigated ? "Investigate again" : "Investigate"}</Button>
        </>
      }
    >
      <div className="space-y-2">
        <JobStatus job={job} label="Investigating" />
        {idea.error && !job.error && !busy && <Notice tone="brick">{idea.error}</Notice>}
        {idea.needsReview && (
          <Notice>
            <p><strong>The product changed since this was recommended.</strong> {idea.needsReview}</p>
            <button type="button" className="mt-1 font-medium underline" onClick={() => act("clear_review", { record: idea.id })}>It still stands</button>
          </Notice>
        )}
      </div>
      <blockquote className="mt-4 border-l-2 border-line pl-3 text-muted">
        <span className="block text-xs">{idea.origin === "pm" ? "Raised by the PM" : "You wrote"}</span>
        <span className="whitespace-pre-wrap">{idea.original}</span>
      </blockquote>
      {investigated && (
        <>
          <p className="mt-5 text-lg font-medium leading-snug">{idea.verdict}</p>
          <Section title="The problem" aside={problem === null && <button type="button" className="text-[13px] text-pine underline" onClick={() => setProblem(idea.problem)}>Edit</button>}>
            {problem === null ? <Prose>{idea.problem}</Prose> : (
              <form
                onSubmit={async (e) => {
                  e.preventDefault();
                  if (await act("set_idea_problem", { id: idea.id, revision: idea.revision, problem })) setProblem(null);
                }}
              >
                <Area autoFocus rows={4} aria-label="Problem" value={problem} onChange={(e) => setProblem(e.target.value)} />
                <div className="mt-2 flex gap-2"><Button primary type="submit">Save</Button><Button onClick={() => setProblem(null)}>Cancel</Button></div>
              </form>
            )}
          </Section>
          <Section title="What exists today"><Prose>{idea.existing}</Prose></Section>
          <Section title={idea.recommendations.length === 1 ? "Recommendation" : "Recommendations"}>
            {!idea.recommendations.length && <p className="text-muted">The PM does not recommend doing anything here.</p>}
            <div className="space-y-3">{idea.recommendations.map((r) => <RecommendationCard key={r.id} product={product} rec={r} />)}</div>
          </Section>
          {idea.options.length > 0 && (
            <Section title="Options compared">
              <table className="w-full text-left">
                <thead className="text-[13px] text-muted"><tr><th className="w-1/3 pb-1 pr-4 font-medium">Option</th><th className="pb-1 pr-4 font-medium">Gains</th><th className="pb-1 font-medium">Costs</th></tr></thead>
                <tbody>
                  {idea.options.map((o) => (
                    <tr key={o.title} className="border-t border-line align-top">
                      <td className="py-2 pr-4"><span className="font-medium">{o.title}</span><span className="block text-muted">{o.description}</span></td>
                      <td className="py-2 pr-4">{o.gains}</td><td className="py-2">{o.costs}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </Section>
          )}
          {idea.evidence.length > 0 && (
            <Section title="Evidence">
              <ul className="space-y-2">
                {idea.evidence.map((e, i) => (
                  <li key={i}><Badge tone={e.stance === "for" ? "pine" : e.stance === "against" ? "amber" : "plain"}>{e.stance}</Badge> {e.claim} <span className="break-all text-[13px] text-muted">{e.source}</span></li>
                ))}
              </ul>
            </Section>
          )}
          {idea.questions.length > 0 && (
            <Section title="Questions for you"><ul className="list-disc space-y-1 pl-5">{idea.questions.map((q) => <li key={q}>{q}</li>)}</ul></Section>
          )}
        </>
      )}
    </Page>
  );
}

const CALLS: Record<Recommendation["call"], string> = { pursue: "Pursue", narrow: "Narrow", test: "Test first", defer: "Defer", decline: "Decline" };

function RecommendationCard({ product, rec }: { product: string; rec: Recommendation }) {
  const { act } = useAction(product);
  const go = useUi((s) => s.go);
  const strategy = useData<Strategy>(product, "get_strategy").data;
  const known = useData<Knowledge>(product, "get_knowledge").data;
  const priority = strategy?.priorities.find((p) => p.id === rec.priorityId);
  const records = known ? [...known.features, ...known.screens, ...known.journeys].filter((r) => rec.recordIds.includes(r.id)) : [];

  return (
    <article className="rounded-lg border border-line bg-white p-4">
      <div className="flex items-start justify-between gap-3">
        <h4 className="text-[15px] font-semibold">{rec.title}</h4>
        <Badge tone={rec.call === "pursue" ? "pine" : "plain"}>{CALLS[rec.call]}</Badge>
      </div>
      <div className="mt-2 space-y-3">
        <Prose>{rec.summary}</Prose>
        <Labelled label="Why"><Prose>{rec.rationale}</Prose></Labelled>
        {rec.ux && <Labelled label="Effect on the experience"><Prose>{rec.ux}</Prose></Labelled>}
        <Labelled label="Priority served">{priority?.title ?? "None. It is recommended on its own merits."}</Labelled>
        {records.length > 0 && (
          <Labelled label="Rests on">
            <span className="flex flex-wrap gap-x-3">{records.map((r) => <button key={r.id} type="button" className="text-pine underline" onClick={() => go("product", r.id)}>{r.name}</button>)}</span>
          </Labelled>
        )}
        {rec.reconsider && <Labelled label="Would change my mind">{rec.reconsider}</Labelled>}
      </div>
      <div className="mt-4 flex items-center gap-2">
        {rec.status === "open" && (
          <>
            <Button
              primary
              onClick={async () => {
                const id = await act<string>("add_to_roadmap", { recommendation: rec.id });
                if (id) go("roadmap", id);
              }}
            >
              Add to Roadmap
            </Button>
            <Button onClick={() => act("reject_recommendation", { id: rec.id, reason: "" })}>Reject</Button>
          </>
        )}
        {rec.status === "accepted" && <><Badge tone="pine">Accepted</Badge>{rec.roadmapId && <Button onClick={() => go("roadmap", rec.roadmapId)}>Open roadmap item</Button>}</>}
        {rec.status === "rejected" && <Badge>Rejected</Badge>}
      </div>
    </article>
  );
}

function Labelled({ label, children }: { label: string; children: React.ReactNode }) {
  return <div><div className="text-[13px] text-muted">{label}</div>{children}</div>;
}
