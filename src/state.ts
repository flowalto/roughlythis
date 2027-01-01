import { useQuery, useQueryClient } from "@tanstack/react-query";
import { create } from "zustand";
import { invoke, invokeJob, type Target } from "./api";

export type View = "strategy" | "product" | "ideas" | "roadmap" | "sources" | "settings";
type Job = { step: string; error?: string };

type Ui = {
  product: string | null;
  view: View;
  /** Open record per view, so moving between menu entries keeps your place. */
  open: Partial<Record<View, string | null>>;
  target: Target | null;
  chatOpen: boolean;
  jobs: Record<string, Job>;
  setProduct: (id: string | null) => void;
  go: (view: View, open?: string | null) => void;
  aim: (target: Target | null) => void;
  /** Aims the conversation and puts the cursor in it. */
  ask: (target: Target) => void;
  asked: number;
  toggleChat: () => void;
  setJob: (key: string, job: Job | null) => void;
  /** Something the app did in the founder's folder that they should know, by product. */
  notes: Record<string, string>;
  setNote: (product: string, note: string | null) => void;
  /** Plan items picked to go to the coding agent together. Null when not picking. */
  picked: string[] | null;
  pick: (items: string[] | null) => void;
  /** What to tell the coding agent about the items just sent. */
  handed: string | null;
  setHanded: (handed: string | null) => void;
};

export const useUi = create<Ui>((set) => ({
  product: null,
  view: "ideas",
  open: {},
  target: null,
  chatOpen: true,
  jobs: {},
  setProduct: (product) => set({ product, view: "ideas", open: {}, target: null, picked: null, handed: null }),
  go: (view, open) => set((s) => ({ view, target: null, open: open === undefined ? s.open : { ...s.open, [view]: open } })),
  aim: (target) => set({ target }),
  asked: 0,
  ask: (target) => set((s) => ({ target, chatOpen: true, asked: s.asked + 1 })),
  toggleChat: () => set((s) => ({ chatOpen: !s.chatOpen })),
  setJob: (key, job) =>
    set((s) => {
      const jobs = { ...s.jobs };
      if (job) jobs[key] = job;
      else delete jobs[key];
      return { jobs };
    }),
  notes: {},
  setNote: (product, note) =>
    set((s) => {
      const notes = { ...s.notes };
      if (note) notes[product] = note;
      else delete notes[product];
      return { notes };
    }),
  picked: null,
  pick: (picked) => set(picked ? { picked, handed: null } : { picked }),
  handed: null,
  setHanded: (handed) => set({ handed }),
}));

/**
 * Reads one of the product's collections. Every key starts with the product id.
 * `every` is for what changes outside the app: milliseconds between looks.
 */
export function useData<T>(product: string, command: string, args: Record<string, unknown> = {}, every?: number) {
  return useQuery({
    queryKey: [product, command, args],
    queryFn: () => invoke<T>(command, { product, ...args }),
    refetchInterval: every ?? false,
    refetchOnMount: every ? "always" : true,
  });
}

/**
 * Work that belongs to a product, not to the screen that started it: it keeps
 * reporting after navigation, and its result refreshes only its own product.
 */
export function useJob(product: string, key: string) {
  const start = useStartJob(product);
  const job = useUi((s) => s.jobs[key]);
  return {
    running: isRunning(job),
    step: job?.step ?? "",
    error: job?.error,
    dismiss: () => useUi.getState().setJob(key, null),
    cancel: () => invoke("cancel_job", { job: key }),
    run: <T,>(command: string, args: Record<string, unknown>) => start<T>(key, command, args),
  };
}

export const isRunning = (job: Job | undefined) => !!job && job.error === undefined;

/** Starts a job by key, for work whose record may not be on screen yet. */
export function useStartJob(product: string) {
  const client = useQueryClient();
  const { setJob } = useUi.getState();
  return async <T,>(key: string, command: string, args: Record<string, unknown>): Promise<T | undefined> => {
      if (isRunning(useUi.getState().jobs[key])) return undefined;
      setJob(key, { step: "Starting" });
      // Shows "drafting", the saved message and so on while the work runs.
      const early = setTimeout(() => client.invalidateQueries({ queryKey: [product] }), 150);
      try {
        const result = await invokeJob<T>(command, key, { product, ...args }, (step) => {
          if (useUi.getState().jobs[key]?.error === undefined) setJob(key, { step });
        });
        setJob(key, null);
        return result;
      } catch (e) {
        setJob(key, String(e) === "Cancelled" ? null : { step: "", error: String(e) });
        return undefined;
      } finally {
        clearTimeout(early);
        await client.invalidateQueries({ queryKey: [product] });
      }
  };
}

/** Why another review is wanted once the running one ends, by product. */
const wanted = new Map<string, string[]>();

/**
 * The PM's look at everything. The only way to start one, and only one runs per
 * product: what comes up meanwhile is gathered into a single review afterwards.
 */
export function useReview(product: string) {
  const key = `review:${product}`;
  const { run, ...job } = useJob(product, key);
  return {
    ...job,
    start: async (because: string) => {
      wanted.set(product, [...(wanted.get(product) ?? []), because]);
      if (isRunning(useUi.getState().jobs[key])) return;
      while (wanted.has(product)) {
        const reasons = wanted.get(product)!;
        wanted.delete(product);
        const done = await run<null>("review_product", { because: reasons.filter(Boolean).join("\n") });
        // Failed or cancelled: going again is up to the founder. What they wrote is
        // saved with the product, so the next review still sees it.
        if (done === undefined) wanted.delete(product);
      }
    },
  };
}

/** A direct edit: no AI, immediate, refreshes the product's data. */
export function useAction(product: string) {
  const client = useQueryClient();
  const { setJob } = useUi.getState();
  const key = `action:${product}`;
  const error = useUi((s) => s.jobs[key]?.error);
  return {
    error,
    dismiss: () => setJob(key, null),
    act: async <T,>(command: string, args: Record<string, unknown>): Promise<T | undefined> => {
      try {
        const result = await invoke<T>(command, { product, ...args });
        setJob(key, null);
        return result ?? (true as T);
      } catch (e) {
        setJob(key, { step: "", error: String(e) });
        return undefined;
      } finally {
        await client.invalidateQueries({ queryKey: [product] });
      }
    },
  };
}
