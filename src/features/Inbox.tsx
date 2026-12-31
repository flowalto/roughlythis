import type { Progress, RoadmapItem } from "../api";
import { useAction, useUi } from "../state";
import { Button, Notice, Prose } from "../ui";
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
