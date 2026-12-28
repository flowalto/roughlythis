import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { type Connection, invoke, type Prompt } from "../api";
import { Area, Badge, Button, Notice, Page, Section } from "../ui";

export function Settings() {
  const prompts = useQuery({ queryKey: ["prompts"], queryFn: () => invoke<Prompt[]>("list_prompts"), staleTime: 0 });
  return (
    <Page title="Settings">
      <Claude />
      <Section title="PM instructions">
        <p className="mb-3 text-muted">Plain Markdown the PM follows in every product. Edits apply from the next request and survive updates to the app.</p>
        <div className="space-y-2">{prompts.data?.map((p) => <PromptEditor key={p.name + p.overridden} prompt={p} />)}</div>
      </Section>
    </Page>
  );
}

function Claude() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: ["claude"], queryFn: () => invoke<Connection>("claude_status") });
  const saved = useQuery({ queryKey: ["claude-path"], queryFn: () => invoke<string | null>("get_claude_path") });
  const [path, setPath] = useState<string | null>(null);
  const c = status.data;
  const test = () => client.invalidateQueries({ queryKey: ["claude"] });
  return (
    <Section title="Claude Code" aside={<Button disabled={status.isFetching} onClick={test}>{status.isFetching ? "Checking…" : "Test connection"}</Button>}>
      <p className="mb-3 text-muted">
        Roughly This has no servers. Your data stays on this computer, and the thinking is done by the Claude Code you already have, which sends the material for each request to Anthropic.
      </p>
      {c && (
        <div className="space-y-2">
          {c.loggedIn && <Notice tone="pine">Connected to Claude Code {c.version}{c.plan && ` on the ${c.plan} plan`}.</Notice>}
          {c.notice && <Notice tone={c.loggedIn ? "amber" : "brick"}>{c.notice} Saved work can still be read, edited and copied.</Notice>}
        </div>
      )}
      <form
        className="mt-3 flex items-end gap-2"
        onSubmit={async (e) => {
          e.preventDefault();
          await invoke("set_claude_path", { path: path || null });
          setPath(null);
          await client.invalidateQueries({ queryKey: ["claude-path"] });
          await test();
        }}
      >
        <label className="flex-1">
          <span className="mb-1 block text-[13px] text-muted">Location. Leave empty to find it automatically.</span>
          <input value={path ?? saved.data ?? ""} placeholder={c?.path ?? ""} onChange={(e) => setPath(e.target.value)} className="w-full rounded-md border border-line bg-white p-2" />
        </label>
        <Button type="submit" disabled={path === null}>Save</Button>
      </form>
    </Section>
  );
}

function PromptEditor({ prompt }: { prompt: Prompt }) {
  const client = useQueryClient();
  const [text, setText] = useState(prompt.text);
  const [error, setError] = useState<string | null>(null);
  const save = async (value: string | null) => {
    try {
      await invoke("set_prompt", { name: prompt.name, text: value });
      setError(null);
      await client.invalidateQueries({ queryKey: ["prompts"] });
    } catch (e) {
      setError(String(e));
    }
  };
  return (
    <details className="rounded-lg border border-line bg-white p-3">
      <summary className="cursor-pointer font-medium">{prompt.name} {prompt.overridden && <Badge tone="amber">Edited</Badge>}</summary>
      <div className="mt-3 space-y-2">
        {error && <Notice tone="brick">{error}</Notice>}
        <Area rows={14} aria-label={`${prompt.name} instructions`} value={text} onChange={(e) => setText(e.target.value)} className="font-mono text-[13px]" />
        <div className="flex gap-2">
          <Button primary disabled={text === prompt.text || !text.trim()} onClick={() => save(text)}>Save</Button>
          {prompt.overridden && <Button onClick={() => save(null)}>Restore default</Button>}
        </div>
      </div>
    </details>
  );
}
