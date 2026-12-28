import { ArrowLeft, MessageCircleQuestion } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import type { Call, Finding, Focus, Idea, IdeaOption, IdeaStatus, Knowledge, PastInvestigation, Recommendation, Strategy } from "../api";
import { useAction, useData, useJob, useUi } from "../state";
import { Area, Badge, Button, JobStatus, Notice, Page, Prose, Section } from "../ui";
import { CALLS, callTone } from "./Ideas";
import { when } from "./Sources";

const STATUSES: { status: IdeaStatus; label: string }[] = [
  { status: "inbox", label: "Not investigated" },
  { status: "investigating", label: "Investigating" },
  { status: "recommended", label: "Has a recommendation" },
  { status: "parked", label: "Parked" },
  { status: "rejected", label: "Rejected" },
];

const BASIS: Record<Finding["basis"], string> = {
  source: "Seen in the code", document: "From your documents", founder: "You said so", web: "Found on the web", inference: "Worked out, not seen", unstated: "Basis not recorded",
};

export function IdeaDetail({ product, idea }: { product: string; idea: Idea }) {
  const { go, aim } = useUi();
  const { act } = useAction(product);
  const job = useJob(product, `idea:${idea.id}`);
  const past = useData<PastInvestigation[]>(product, "list_investigations", { idea: idea.id }).data ?? [];
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => aim({ id: idea.id, label: `Ideas / ${idea.title}`, focus: null }), [aim, idea.id, idea.title]);
  const investigated = !!idea.verdict;
  const busy = job.running || idea.status === "investigating";

  return (
    <Page
      title={idea.title}
      actions={
        <>
          <Button onClick={() => go("ideas", null)}><ArrowLeft size={14} /> All ideas</Button>
          <select
            aria-label="Status"
            value={idea.status}
            onChange={(e) => act("move_idea", { id: idea.id, status: e.target.value, index: 0 })}
            className="rounded-md border border-line bg-white px-2 py-1.5 text-[13px]"
          >
            {STATUSES.map((s) => <option key={s.status} value={s.status} disabled={s.status === "investigating"}>{s.label}</option>)}
          </select>
          <Button primary={!investigated} disabled={busy} onClick={() => job.run("investigate_idea", { id: idea.id })}>{investigated ? "Investigate again" : "Investigate"}</Button>
        </>
      }
    >
      <div className="space-y-2">
        <JobStatus job={job} label="Investigating" />
        {idea.error && !job.error && !busy && <Notice tone="error">{idea.error}</Notice>}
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
          {idea.confidence && <p className="mt-1.5 text-muted"><span className="font-medium text-ink">{idea.confidence[0].toUpperCase() + idea.confidence.slice(1)} confidence.</span> {idea.confidenceReason}</p>}

          <Section title={idea.recommendations.length === 1 ? "Recommendation" : "Recommendations"}>
            {!idea.recommendations.length && <p className="text-muted">The PM does not recommend doing anything here. You can still pick one of the options below.</p>}
            <div className="space-y-3">{idea.recommendations.map((r) => <RecommendationCard key={r.id} product={product} idea={idea} rec={r} />)}</div>
          </Section>

          <Section title="The problem" aside={problem === null && <LinkButton onClick={() => setProblem(idea.problem)}>Correct this</LinkButton>}>
            {problem === null ? <Prose>{idea.problem}</Prose> : (
              <form
                onSubmit={async (e) => {
                  e.preventDefault();
                  if (!(await act("set_idea_problem", { id: idea.id, revision: idea.revision, problem }))) return;
                  setProblem(null);
                  void job.run("investigate_idea", { id: idea.id, because: "You corrected the problem." });
                }}
              >
                <Area autoFocus rows={4} aria-label="Problem" value={problem} onChange={(e) => setProblem(e.target.value)} />
                <div className="mt-2 flex gap-2"><Button primary type="submit" disabled={busy || problem === idea.problem}>Save and look again</Button><Button onClick={() => setProblem(null)}>Cancel</Button></div>
              </form>
            )}
          </Section>
          {idea.affected && <Section title="Who has it"><Prose>{idea.affected}</Prose></Section>}
          <Section title="What exists today"><Prose>{idea.existing}</Prose></Section>
          <Options product={product} idea={idea} />
          <Findings idea={idea} />
          {idea.assumptions.length > 0 && (
            <Section title="Taken for granted"><ul className="list-disc space-y-1 pl-5">{idea.assumptions.map((a) => <li key={a}>{a}</li>)}</ul></Section>
          )}
          {idea.questions.length > 0 && (
            <Section title="Your answer could change this"><ul className="list-disc space-y-1 pl-5">{idea.questions.map((q) => <li key={q}>{q}</li>)}</ul></Section>
          )}
          <History past={past} />
        </>
      )}
    </Page>
  );
}

function LinkButton({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return <button type="button" className="text-[13px] text-link underline" onClick={onClick}>{children}</button>;
}

/** Points the conversation at one part of the idea. */
function Ask({ idea, focus, label }: { idea: Idea; focus: Focus; label: string }) {
  const ask = useUi((s) => s.ask);
  return (
    <button
      type="button"
      aria-label={`Ask about: ${label}`}
      onClick={() => ask({ id: idea.id, label: `Ideas / ${idea.title} / ${label.replaceAll(" / ", ", ")}`, focus })}
      className="inline-flex shrink-0 items-center gap-1 text-[13px] text-link underline"
    >
      <MessageCircleQuestion size={14} /> Ask
    </button>
  );
}

function RecommendationCard({ product, idea, rec }: { product: string; idea: Idea; rec: Recommendation }) {
  const { act } = useAction(product);
  const go = useUi((s) => s.go);
  const strategy = useData<Strategy>(product, "get_strategy").data;
  const known = useData<Knowledge>(product, "get_knowledge").data;
  const [deciding, setDeciding] = useState<"overrule" | "reject" | null>(null);
  const priority = strategy?.priorities.find((p) => p.id === rec.priorityId);
  const records = known ? [...known.features, ...known.screens, ...known.journeys].filter((r) => rec.recordIds.includes(r.id)) : [];
  const call = rec.founderCall ?? rec.call;
  const yours = rec.origin === "founder";

  return (
    <article className={`rounded-lg border bg-white p-4 ${rec.status === "rejected" ? "border-line opacity-75" : "border-line"}`}>
      <div className="flex items-start justify-between gap-3">
        <h4 className="text-[15px] font-semibold">{rec.title}</h4>
        <div className="flex shrink-0 items-center gap-2">
          {yours ? <Badge tone="brand">Your choice</Badge> : <Badge tone={callTone(rec.call)}>PM: {CALLS[rec.call]}</Badge>}
          {!yours && rec.founderCall && <Badge tone="brand">You: {CALLS[rec.founderCall]}</Badge>}
        </div>
      </div>
      {rec.founderReason && <p className="mt-2 rounded-md bg-brand-soft px-3 py-2 text-[13px]"><span className="font-medium text-link">Your reason:</span> {rec.founderReason}</p>}
      <div className="mt-2 space-y-3">
        <Prose>{rec.summary}</Prose>
        <Labelled label={yours ? "What it gains" : "Why"}><Prose>{rec.rationale}</Prose></Labelled>
        {rec.objection && <Labelled label={yours ? "What it costs" : "Strongest argument against"}><Prose>{rec.objection}</Prose></Labelled>}
        <details className="group">
          <summary className="cursor-pointer text-[13px] text-link">More on this recommendation</summary>
          <div className="mt-2 space-y-3">
            {rec.displaces && <Labelled label="What it pushes back">{rec.displaces}</Labelled>}
            {rec.ux && <Labelled label="Effect on the experience"><Prose>{rec.ux}</Prose></Labelled>}
            <Labelled label="Priority served">{priority?.title ?? (yours ? "Not assessed" : "None. It is recommended on its own merits.")}</Labelled>
            {records.length > 0 && (
              <Labelled label="Rests on">
                <span className="flex flex-wrap gap-x-3">{records.map((r) => <LinkButton key={r.id} onClick={() => go("product", r.id)}>{r.name}</LinkButton>)}</span>
              </Labelled>
            )}
            {rec.reconsider && <Labelled label="Would change the PM's mind">{rec.reconsider}</Labelled>}
          </div>
        </details>
      </div>

      {deciding ? (
        <Decide
          rec={rec}
          kind={deciding}
          onCancel={() => setDeciding(null)}
          onSave={async (chosen, reason) => {
            const done = chosen ? await act("override_recommendation", { id: rec.id, call: chosen, reason }) : await act("reject_recommendation", { id: rec.id, reason });
            if (done) setDeciding(null);
          }}
        />
      ) : (
        <div className="mt-4 flex flex-wrap items-center gap-2">
          {rec.status === "open" && (
            <>
              <Button
                primary={call !== "defer" && call !== "decline"}
                onClick={async () => {
                  const id = await act<string>("add_to_roadmap", { recommendation: rec.id });
                  if (id) go("roadmap", id);
                }}
              >
                Add to Roadmap
              </Button>
              {!yours && !rec.founderCall && <Button onClick={() => setDeciding("overrule")}>Overrule</Button>}
              {rec.founderCall && !yours && <Button onClick={() => act("override_recommendation", { id: rec.id, call: null, reason: "" })}>Withdraw my call</Button>}
              <Button onClick={() => setDeciding("reject")}>Reject</Button>
            </>
          )}
          {rec.status === "accepted" && <><Badge tone="brand">On your roadmap</Badge>{rec.roadmapId && <Button onClick={() => go("roadmap", rec.roadmapId)}>Open plan</Button>}</>}
          {rec.status === "rejected" && <><Badge>You rejected this</Badge><Button onClick={() => act("reopen_recommendation", { id: rec.id })}>Reopen</Button></>}
          <span className="ml-auto"><Ask idea={idea} focus={{ kind: "recommendation", key: rec.id }} label={rec.title} /></span>
        </div>
      )}
    </article>
  );
}

function Decide({ rec, kind, onSave, onCancel }: { rec: Recommendation; kind: "overrule" | "reject"; onSave: (call: Call | null, reason: string) => void; onCancel: () => void }) {
  const others = (Object.keys(CALLS) as Call[]).filter((c) => c !== rec.call);
  const [call, setCall] = useState<Call>(others[0]);
  const [reason, setReason] = useState("");
  return (
    <form
      className="mt-4 space-y-3 rounded-md bg-panel p-3"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(kind === "overrule" ? call : null, reason);
      }}
    >
      {kind === "overrule" && (
        <fieldset>
          <legend className="mb-1.5 text-[13px]">The PM says {CALLS[rec.call].toLowerCase()}. You say:</legend>
          <div className="flex flex-wrap gap-4">
            {others.map((c) => <label key={c} className="flex items-center gap-1.5"><input type="radio" name={rec.id} checked={call === c} onChange={() => setCall(c)} />{CALLS[c]}</label>)}
          </div>
        </fieldset>
      )}
      <label className="block">
        <span className="mb-1 block text-[13px]">Why? The PM will take this into account from now on. <span className="text-muted">Optional</span></span>
        <Area autoFocus rows={2} value={reason} onChange={(e) => setReason(e.target.value)} />
      </label>
      <div className="flex gap-2"><Button primary type="submit">{kind === "overrule" ? "Save my call" : "Reject"}</Button><Button onClick={onCancel}>Cancel</Button></div>
    </form>
  );
}

function Options({ product, idea }: { product: string; idea: Idea }) {
  const { act } = useAction(product);
  if (!idea.options.length) return null;
  const taken = (o: IdeaOption) => idea.recommendations.some((r) => r.title.toLowerCase() === o.title.trim().toLowerCase());
  return (
    <Section title="Options weighed">
      <ul className="divide-y divide-line border-y border-line">
        {idea.options.map((o) => (
          <li key={o.title} className="py-3">
            <div className="flex items-start justify-between gap-3">
              <p className="font-medium">{o.title} {o.chosen && <Badge tone="brand">PM's pick</Badge>}</p>
              <div className="flex shrink-0 items-center gap-3">
                {!o.chosen && !taken(o) && <LinkButton onClick={() => act("choose_option", { idea: idea.id, title: o.title, reason: "" })}>Do this instead</LinkButton>}
                <Ask idea={idea} focus={{ kind: "option", key: o.title }} label={o.title} />
              </div>
            </div>
            <p className="mt-0.5 text-muted">{o.description}</p>
            <dl className="mt-2 grid grid-cols-[6rem_1fr] gap-x-3 gap-y-1">
              <dt className="text-muted">Gains</dt><dd>{o.gains}</dd>
              <dt className="text-muted">Costs</dt><dd>{o.costs}</dd>
              {o.why && <><dt className="text-muted">{o.chosen ? "Picked because" : "Passed over"}</dt><dd>{o.why}</dd></>}
            </dl>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function Findings({ idea }: { idea: Idea }) {
  if (!idea.findings.length) return null;
  return (
    <Section title="What the PM found">
      <ul className="divide-y divide-line border-y border-line">
        {idea.findings.map((f, i) => (
          <li key={i} className="py-3">
            <div className="flex items-start justify-between gap-3">
              <p className="font-medium">{f.question || f.finding}</p>
              <Ask idea={idea} focus={{ kind: "finding", key: f.finding }} label={f.question || f.finding} />
            </div>
            {f.question && <p className="mt-0.5">{f.finding}</p>}
            <p className="mt-1.5 flex flex-wrap items-center gap-1.5 text-[13px] text-muted">
              {f.stance !== "context" && <Badge tone={f.stance === "for" ? "brand" : "warn"}>{f.stance === "for" ? "For the idea" : "Against the idea"}</Badge>}
              <Badge tone={f.basis === "inference" ? "warn" : "plain"}>{BASIS[f.basis]}</Badge>
              <span className="min-w-0 break-words">{f.source}</span>
            </p>
          </li>
        ))}
      </ul>
    </Section>
  );
}

/** What the agent was seen to do, and every earlier conclusion. */
function History({ past }: { past: PastInvestigation[] }) {
  if (!past.length) return null;
  return (
    <Section title={past.length === 1 ? "How it was investigated" : `Investigated ${past.length} times`}>
      <div className="space-y-2">
        {past.map((p, i) => (
          <details key={p.id} className="rounded-lg border border-line bg-white p-3">
            <summary className="cursor-pointer">
              {when(p.finishedAt)} <span className="text-muted">{i === 0 ? "Current." : ""} {p.promptedBy && `Because: ${p.promptedBy}`}</span>
            </summary>
            <div className="mt-3 space-y-3">
              {i > 0 && (
                <>
                  <Labelled label="What the PM thought then">{p.result.verdict}</Labelled>
                  {p.result.recommendations.length > 0 && (
                    <Labelled label="Recommended"><ul>{p.result.recommendations.map((r) => <li key={r.title}>{CALLS[r.call]}: {r.title}</li>)}</ul></Labelled>
                  )}
                </>
              )}
              {p.sources.length > 0 && <Labelled label="The code it was given"><ul>{p.sources.map((s) => <li key={s} className="break-words">{s}</li>)}</ul></Labelled>}
              <Labelled label="What it looked at, as recorded by the app">
                {p.activity.length ? <ol className="list-decimal space-y-0.5 pl-6 text-[13px]">{p.activity.map((a) => <li key={a} className="break-words">{a}</li>)}</ol> : "Nothing beyond what it was given."}
              </Labelled>
            </div>
          </details>
        ))}
      </div>
    </Section>
  );
}

function Labelled({ label, children }: { label: string; children: ReactNode }) {
  return <div><div className="text-[13px] text-muted">{label}</div>{children}</div>;
}
