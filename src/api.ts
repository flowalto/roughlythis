import { Channel, invoke } from "@tauri-apps/api/core";

export type Product = { id: string; name: string };
export type PriorityDraft = { title: string; beneficiary: string; test: string; tradeoff: string; rationale: string };
export type Priority = PriorityDraft & { id: string; status: "proposed" | "approved"; revision: number };
export type Strategy = { name: string; description: string; overview: string; priorities: Priority[] };
export type SourceRef = { path: string; symbol: string };
export type Correction = { id: string; recordId: string; field: string; value: string; observed: string; conflict: string | null };
export type Feature = {
  id: string; parentId: string | null; name: string; purpose: string; behaviour: string; audience: string; availability: string; refs: SourceRef[];
};
export type UiElement = { kind: string; label: string; detail: string; required: boolean };
export type Screen = {
  id: string; parentId: string | null; name: string; route: string; purpose: string; audience: string; reachedFrom: string;
  elements: UiElement[]; featureIds: string[]; refs: SourceRef[];
};
export type Journey = {
  id: string; name: string; actor: string; goal: string; trigger: string; success: string; recovery: string;
  steps: { screenId: string | null; action: string; result: string }[]; refs: SourceRef[];
};
export type Knowledge = { overview: string; features: Feature[]; screens: Screen[]; journeys: Journey[]; corrections: Correction[] };
export type Scan = {
  id: string; status: "running" | "complete" | "failed" | "cancelled"; reads: Copy; commitSha: string | null; branch: string | null; dirty: boolean;
  gaps: string[]; changes: string[]; error: string | null; startedAt: string; finishedAt: string | null;
};
/** Which copy of a source: the folder on this computer or the one on GitHub. */
export type Copy = "local" | "github";
export type Source = {
  id: string; kind: "git" | "folder"; path: string; purpose: string; repo: string | null; gitRef: string | null; reads: Copy; skip: string[];
  /** Where the coding agent works and has its inbox. One source at most. */
  main: boolean; lastScan: Scan | null; baselineAt: string | null;
  /** When GitHub was last looked at for finished work. */
  checkedAt: string | null;
};
export type Tip = { branch: string | null; commit: string };
export type Link = {
  repo: string | null; local: Tip | null; github: Tip | null; branches: string[]; ahead: number; behind: number;
  outgoing: string[]; incoming: string[]; uncommitted: string[]; unrelated: boolean; checkedAt: number | null; problem: string | null;
};
export type Account = { problem: string | null; repos: string[] };
export type Survey = { manifest: Record<string, string>; commit: string | null; branch: string | null; dirty: boolean; gaps: string[] };
export type ScanOutcome = { outcome: "unchanged" } | { outcome: "updated"; changes: string[]; affected: number };
export type Reason = { basis: "you" | "code" | "document" | "web" | "guess"; text: string };
export type Size = "" | "quick" | "evening" | "weekend";
/** `rank` is the PM's order of worth. The list arrives in the founder's own order. */
export type Idea = {
  id: string; original: string; origin: "founder" | "pm"; liked: boolean; title: string; take: string; reasons: Reason[]; against: string; size: Size; rank: number | null;
  /** `updatedAt` is when it was written or the founder last spoke about it or its plan. */
  open: boolean; judgedAt: string | null; updatedAt: string; itemId: string | null; milestone: number | null; pinned: boolean; built: boolean;
  /** `mergedInto` is the idea it is part of now, `sameAs` one the PM thinks is the same work, `merged` all that is part of it. */
  mergedInto: string | null; sameAs: string | null; merged: { id: string; title: string; original: string; origin: "founder" | "pm" }[];
};
export type Milestone = { position: number; title: string; proof: string };
export type Board = { headline: string; reviewedAt: string | null; milestones: Milestone[] };
export type FrameElement =
  | { kind: "heading" | "text"; text: string }
  | { kind: "notice"; tone: string; text: string }
  | { kind: "field"; label: string; value: string; required: boolean; error: string | null }
  | { kind: "table"; columns: string[]; rows: string[][] }
  | { kind: "button"; label: string; primary: boolean; target: string | null }
  | { kind: "menu"; label: string; items: { label: string; target: string | null }[] }
  | { kind: "row"; label: string; value: string }
  | { kind: "lines"; count: number }
  | { kind: "picture"; label: string }
  | { kind: "pin"; text: string }
  | { kind: "columns"; columns: { title: string; children: FrameElement[] }[] }
  | { kind: "group" | "dialog"; title: string; children: FrameElement[] };
export type Frame = { key: string; name: string; kind: "existing" | "proposed"; goal: string; menu: string[]; active: string | null; elements: FrameElement[]; assumptions: string[] };
export type RoadmapItem = {
  id: string; kind: "build" | "founder"; ideaId: string | null; title: string; note: string; size: Size; milestone: number | null; pinned: boolean; builtAt: string | null;
  /** The PM's sentence on what is there now. Empty unless the PM took it off the list. */
  builtWhy: string;
  story: string; builds: string[]; workedIf: string; stopIf: string; files: string[]; risk: string;
  planStatus: "none" | "drafting" | "ready" | "failed"; needsReview: string | null; error: string | null; revision: number;
  frames: Frame[]; handoff: { id: string; prompt: string; copiedAt: string | null; stale: boolean } | null;
};
/** How an item sent to the coding agent is getting on. `changed` means the plan or prompt moved on after it was sent. */
export type Progress = { state: "inbox" | "active" | "done"; result: string | null; sentAt: string; changed: boolean };
export type Change =
  | { type: "correction"; correctionId: string; field: string; value: string; observed: string }
  // From before the PM judged ideas together. Still in old conversations.
  | { type: "problem"; before: string; value: string }
  | { type: "frames"; keys: string[] }
  | { type: "reopened" };
export type Message = { id: string; targetId: string; targetLabel: string; role: "user" | "pm"; content: string; change: Change[] | null; createdAt: string };
/** `focus` is the one part of the record being asked about. */
export type Focus = { kind: "frame"; key: string };
export type Target = { id: string; label: string; focus: Focus | null };
export type Connection = { path: string | null; version: string | null; loggedIn: boolean; method: string | null; plan: string | null; notice: string | null };
export type Prompt = { name: string; text: string; overridden: boolean };

/** A command that talks to Claude: reports progress and can be cancelled by job key. */
export function invokeJob<T>(command: string, job: string, args: Record<string, unknown>, onStep: (step: string) => void): Promise<T> {
  const progress = new Channel<string>();
  progress.onmessage = onStep;
  return invoke<T>(command, { ...args, job, progress });
}

export { invoke };
