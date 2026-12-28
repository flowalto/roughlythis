import type { Frame, FrameElement } from "../api";

/** Draws the fixed wireframe vocabulary. Buttons only move between frames. */
export function FrameView({ frame, onGo }: { frame: Frame; onGo: (key: string) => void }) {
  return (
    <div className="min-h-64 space-y-3 rounded-lg border-2 border-ink/70 bg-white p-5">
      {frame.elements.map((e, i) => <Element key={i} element={e} onGo={onGo} />)}
    </div>
  );
}

function Go({ label, target, onGo, className }: { label: string; target: string | null; onGo: (key: string) => void; className: string }) {
  return (
    <button type="button" disabled={!target} title={target ? undefined : "Does not lead anywhere in this flow"} onClick={() => target && onGo(target)} className={`${className} enabled:cursor-pointer enabled:underline disabled:cursor-default`}>
      {label}
    </button>
  );
}

function Element({ element: e, onGo }: { element: FrameElement; onGo: (key: string) => void }) {
  switch (e.kind) {
    case "heading":
      return <p className="text-base font-semibold">{e.text}</p>;
    case "text":
      return <p>{e.text}</p>;
    case "notice":
      return <p className={`rounded border px-3 py-2 ${e.tone === "error" ? "border-brick text-brick" : "border-ink/40"}`}>{e.text}</p>;
    case "field":
      return (
        <div>
          <p className="text-[13px]">{e.label}{e.required && " (required)"}</p>
          <p className={`mt-0.5 min-h-8 rounded border px-2 py-1.5 ${e.error ? "border-brick" : "border-ink/40"}`}>{e.value}</p>
          {e.error && <p className="mt-0.5 text-[13px] text-brick">{e.error}</p>}
        </div>
      );
    case "table":
      return (
        <table className="w-full border border-ink/40 text-left">
          <thead><tr>{e.columns.map((c, i) => <th key={i} className="border-b border-ink/40 px-2 py-1 font-medium">{c}</th>)}</tr></thead>
          <tbody>{e.rows.map((r, i) => <tr key={i}>{r.map((c, j) => <td key={j} className="border-b border-line px-2 py-1">{c}</td>)}</tr>)}</tbody>
        </table>
      );
    case "button":
      return <Go label={e.label} target={e.target} onGo={onGo} className={`mr-2 inline-block rounded border border-ink/70 px-3 py-1.5 ${e.primary ? "bg-ink text-white" : ""}`} />;
    case "menu":
      return (
        <div className="flex flex-wrap items-center gap-3 border-b border-ink/30 pb-2">
          <span className="text-[13px] text-muted">{e.label}</span>
          {e.items.map((i, n) => <Go key={n} label={i.label} target={i.target} onGo={onGo} className="" />)}
        </div>
      );
    case "group":
    case "dialog":
      return (
        <div className={`space-y-3 rounded border p-3 ${e.kind === "dialog" ? "border-2 border-ink/70 bg-paper" : "border-ink/30"}`}>
          <p className="font-medium">{e.title}</p>
          {e.children.map((c, i) => <Element key={i} element={c} onGo={onGo} />)}
        </div>
      );
  }
}
