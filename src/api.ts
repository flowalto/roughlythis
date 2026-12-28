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
  lastScan: Scan | null; baselineAt: string | null;
};
export type Tip = { branch: string | null; commit: string };
export type Link = {
  repo: string | null; local: Tip | null; github: Tip | null; branches: string[]; ahead: number; behind: number;
  outgoing: string[]; incoming: string[]; uncommitted: string[]; unrelated: boolean; checkedAt: number | null; problem: string | null;
};
export type Account = { problem: string | null; repos: string[] };
export type Survey = { manifest: Record<string, string>; commit: string | null; branch: string | null; dirty: boolean; gaps: string[] };
export type ScanOutcome = { outcome: "unchanged" } | { outcome: "updated"; changes: string[]; affected: number };
export type Call = "pursue" | "narrow" | "test" | "defer" | "decline";
export type Recommendation = {
  id: string; origin: "pm" | "founder"; title: string; call: Call; founderCall: Call | null; founderReason: string;
  summary: string; rationale: string; ux: string; objection: string; displaces: string;
  priorityId: string | null; reconsider: string; status: "open" | "accepted" | "rejected"; needsReview: string | null; recordIds: string[]; roadmapId: string | null;
};
export type IdeaStatus = "inbox" | "investigating" | "recommended" | "parked" | "rejected";
export type Finding = { question: string; finding: string; basis: "source" | "founder" | "document" | "web" | "inference" | "unstated"; stance: "for" | "against" | "context"; source: string };
export type IdeaOption = { title: string; description: string; gains: string; costs: string; chosen?: boolean | null; why?: string };
/** What an investigation concluded. Kept whole in the history. */
export type Conclusion = {
  title: string; problem: string; affected: string; existing: string; verdict: string; confidence: "high" | "medium" | "low" | ""; confidenceReason: string;
  findings: Finding[]; assumptions: string[]; options: IdeaOption[]; questions: string[];
};
export type Idea = Conclusion & {
  id: string; original: string; origin: "founder" | "pm"; status: IdeaStatus; needsReview: string | null; error: string | null; revision: number;
  createdAt: string; investigatedAt: string | null; recommendations: Recommendation[];
};
export type PastInvestigation = {
  id: string; promptedBy: string; activity: string[]; sources: string[]; result: Conclusion & { recommendations: { title: string; call: Call }[] }; finishedAt: string;
};
export type FrameElement =
  | { kind: "heading" | "text"; text: string }
  | { kind: "notice"; tone: string; text: string }
  | { kind: "field"; label: string; value: string; required: boolean; error: string | null }
  | { kind: "table"; columns: string[]; rows: string[][] }
  | { kind: "button"; label: string; primary: boolean; target: string | null }
  | { kind: "menu"; label: string; items: { label: string; target: string | null }[] }
  | { kind: "group" | "dialog"; title: string; children: FrameElement[] };
export type Frame = { key: string; name: string; kind: "existing" | "proposed"; goal: string; elements: FrameElement[]; assumptions: string[] };
export type Lane = "now" | "next" | "later" | "done";
export type RoadmapItem = {
  id: string; title: string; outcome: string; scope: string; exclusions: string; risks: string; successCheck: string; lane: Lane;
  planStatus: "none" | "drafting" | "ready" | "failed"; needsReview: string | null; error: string | null; revision: number;
  stories: { story: string; failurePath: string }[]; frames: Frame[];
  handoff: { id: string; prompt: string; copiedAt: string | null; stale: boolean } | null; ideaIds: string[];
};
export type Change =
  | { type: "correction"; correctionId: string; field: string; value: string; observed: string }
  | { type: "problem"; before: string; value: string }
  | { type: "frames"; keys: string[] };
export type Message = { id: string; targetId: string; targetLabel: string; role: "user" | "pm"; content: string; change: Change[] | null; createdAt: string };
/** `focus` is the one part of the record being asked about. */
export type Focus = { kind: "frame" | "recommendation" | "option" | "finding"; key: string };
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
