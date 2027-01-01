import { useId, useState } from "react";
import type { Idea } from "../api";
import { useAction, useData, useReview, useUi } from "../state";
import { Button } from "../ui";

/** Merging and its undo. Both change what the PM should think, so it looks again. */
function useMerge(product: string) {
  const { act } = useAction(product);
  const review = useReview(product);
  return {
    merge: async (from: Idea, into: Idea) => {
      if (!(await act("merge_idea", { id: from.id, into: into.id }))) return false;
      void review.start(`The founder merged "${from.title}" into "${into.title}".`);
      return true;
    },
    split: async (id: string, title: string, from: Idea) => {
      if (await act("split_idea", { id })) void review.start(`The founder split "${title}" out of "${from.title}".`);
    },
  };
}

const canMerge = (i: Idea) => i.open && !i.built;

/** The PM's hunch that an idea repeats another, one click from being settled. */
export function SameWork({ product, idea, ideas }: { product: string; idea: Idea; ideas: Idea[] }) {
  const { merge } = useMerge(product);
  const other = ideas.find((i) => i.id === idea.sameAs && canMerge(i));
  if (!other) return null;
  return (
    <div className="mt-1.5 text-[13px]" onClick={(e) => e.stopPropagation()}>
      <p className="text-warn">Same work as {other.title}?</p>
      <Button
        small
        aria-label={`Merge ${idea.title} into ${other.title}`}
        className="mt-1"
        onClick={async () => { if (await merge(idea, other)) requestAnimationFrame(() => document.getElementById(`idea-${other.id}`)?.focus()); }}
      >
        Merge
      </Button>
    </div>
  );
}

/** Makes an idea part of another that the founder picks, and lists what is part of it. */
export function Merging({ product, idea }: { product: string; idea: Idea }) {
  const ideas = useData<Idea[]>(product, "list_ideas").data ?? [];
  const { merge, split } = useMerge(product);
  const { view, go } = useUi();
  const [into, setInto] = useState("");
  const name = useId();
  const others = ideas.filter((i) => i.id !== idea.id && canMerge(i)).sort((a, b) => a.title.localeCompare(b.title));
  const other = others.find((i) => i.id === into);
  return (
    <>
      {idea.merged.length > 0 && (
        <div>
          <h4 className="font-semibold">Merged into this</h4>
          <ul>
            {idea.merged.map((m) => (
              <li key={m.id} className="mt-1.5 flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <p>{m.title}</p>
                  {m.original.trim() !== m.title && <p className="whitespace-pre-wrap text-muted">{m.origin === "founder" && "You wrote: "}{m.original}</p>}
                </div>
                <Button aria-label={`Split out ${m.title}`} onClick={() => split(m.id, m.title, idea)}>Split out</Button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {canMerge(idea) && others.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <label htmlFor={name}>Same as another idea?</label>
          <select id={name} value={into} onChange={(e) => setInto(e.target.value)} className="min-w-0 max-w-xs rounded border border-line bg-white px-1.5 py-1 text-[13px]">
            <option value="">Choose it</option>
            {others.map((i) => <option key={i.id} value={i.id}>{i.title}</option>)}
          </select>
          {/* The one that is left is shown next, since this one is now inside it. */}
          {other && <Button onClick={async () => { if (await merge(idea, other)) go(view, view === "ideas" ? other.id : null); }}>Merge into it</Button>}
        </div>
      )}
    </>
  );
}
