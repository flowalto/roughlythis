import type { Progress, RoadmapItem } from "../api";
import { useAction, useUi } from "../state";
import { Button, Notice, Prose } from "../ui";
import { pictures } from "./picture";
import { when } from "./Sources";

/** What to tell the founder after a command that may have changed their CLAUDE.md. */
export const setUpNote = (folder: unknown) =>
  typeof folder === "string"
    ? `Roughly This added a short section to CLAUDE.md in ${folder}, and an inbox beside it that Git ignores. Commit CLAUDE.md if the folder is in Git, and start a new Claude Code session so it reads it.`
    : null;

export function FolderNote({ product }: { product: string }) {
  const note = useUi((s) => s.notes[product]);
  const setNote = useUi((s) => s.setNote);
  return note ? <Notice tone="brand" onDismiss={() => setNote(product, null)}>{note}</Notice> : null;
}

/** Leaves items for Claude Code together, with their wireframes. False if nothing was sent. */
export function useSend(product: string) {
  const { act } = useAction(product);
  const setNote = useUi((s) => s.setNote);
  return async (sending: { item: RoadmapItem; prompt: string }[]) => {
    const items = [];
    for (const { item, prompt } of sending) items.push({ id: item.id, handoff: item.handoff!.id, prompt, pictures: await pictures(item.frames) });
    // The folder if its CLAUDE.md changed, true if it did not, undefined if nothing was sent.
    const done = await act<string | true>("send_to_inbox", { items });
    if (done === undefined) return false;
    const all = sending.reduce((n, { item }) => n + item.frames.length, 0);
    const missing = all - items.reduce((n, i) => n + i.pictures.length, 0);
    const note = [setUpNote(done), missing > 0 && `${missing} of ${all} wireframes could not be made into pictures. Claude Code got them as text.`].filter(Boolean).join(" ");
    if (note) setNote(product, note);
    return true;
  };
}

/** The same as `Sent`, in the few words a card has room for. */
export const progress = (sent: Progress) =>
  sent.state === "done" ? "Claude Code says this is done" : sent.state === "active" ? "Claude Code has picked this up" : sent.result ? "Claude Code put this back" : "In Claude Code's inbox";

/** Where a sent item is now, and what the agent wrote about it. */
export function Sent({ product, item, sent }: { product: string; item: RoadmapItem; sent: Progress }) {
  const { act } = useAction(product);
  const back = sent.state === "inbox" && !!sent.result;
  return (
    <Notice tone={back ? "warn" : "brand"}>
      {sent.state === "inbox" && !back && <p>This is in Claude Code's inbox. Tell it: <b className="font-semibold">“I dropped something in your inbox.”</b></p>}
      {back && <p>Claude Code started this and put it back in its inbox.</p>}
      {sent.state === "active" && <p>Claude Code has picked this up.</p>}
      {sent.state === "done" && <p>Claude Code says this is done.</p>}
      <p className="text-muted">Sent {when(sent.sentAt)}</p>
      {sent.changed && <p className="mt-1">{sent.state === "inbox" ? "The plan changed since. Send it again to replace that copy." : "The plan changed since. Claude Code has the earlier version. Sending it again adds a new one."}</p>}
      {sent.result && <details open className="mt-1.5"><summary className="cursor-pointer font-medium">What it wrote</summary><div className="mt-1"><Prose>{sent.result}</Prose></div></details>}
      {sent.state === "done" && !item.builtAt && <Button className="mt-2" onClick={() => act("set_built", { id: item.id, built: true })}>It's built</Button>}
    </Notice>
  );
}
