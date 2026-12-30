import type { Frame, FrameElement } from "../api";

const WIDTH = 760;
const HEIGHT = 480;

const Pin = ({ n }: { n: number }) => (
  <span className="mr-2 inline-grid size-6 shrink-0 place-items-center rounded-full bg-brand align-middle text-[14px] font-bold text-ink">{n}</span>
);

/** Every pin in the order they are drawn, which is also their numbering. */
export function pins(elements: FrameElement[]): string[] {
  return elements.flatMap((e) => {
    if (e.kind === "pin") return [e.text];
    if (e.kind === "columns") return e.columns.flatMap((c) => pins(c.children));
    if (e.kind === "group" || e.kind === "dialog") return pins(e.children);
    return [];
  });
}

/**
 * Draws the fixed wireframe vocabulary: always a whole page in outline, scaled to
 * fit. With `onGo`, buttons move between frames; without it the page is a picture.
 */
export function FrameView({ frame, scale, onGo }: { frame: Frame; scale: number; onGo?: (key: string) => void }) {
  return (
    // Zoom rather than transform, so the page takes up only the room it shows.
    <div style={{ zoom: scale, width: WIDTH, minHeight: HEIGHT, borderWidth: Math.min(4, 1.2 / scale) }} className="flex overflow-hidden rounded-lg border-muted/70 bg-white text-left text-[16px] leading-snug text-[#33312c]">
      {frame.menu.length > 0 && (
        <div className="w-33 shrink-0 bg-[#e4e2dc] px-3 py-4 text-[14px] text-[#6b675e]">
          {frame.menu.map((m, i) => <p key={i} className={`truncate rounded px-1.5 py-1 ${m === frame.active ? "bg-white font-semibold text-ink" : ""}`}>{m}</p>)}
        </div>
      )}
      <div className="min-w-0 flex-1 px-5 py-4"><Elements elements={frame.elements} first={1} onGo={onGo} /></div>
    </div>
  );
}

function Elements({ elements, first, onGo }: { elements: FrameElement[]; first: number; onGo?: (key: string) => void }) {
  let next = first;
  let pinned: number | null = null;
  return (
    <div className="space-y-2">
      {elements.map((e, i) => {
        if (e.kind === "pin") {
          pinned = next++;
          return null;
        }
        const pin = pinned;
        const from = next;
        pinned = null;
        next += pins([e]).length;
        const inline = e.kind === "button";
        return (
          <div key={i} className={inline ? "mr-2 inline-flex items-center" : pin ? "flex items-start" : ""}>
            {pin && <Pin n={pin} />}
            <div className={inline ? "" : "min-w-0 flex-1"}><Element element={e} first={from} onGo={onGo} /></div>
          </div>
        );
      })}
    </div>
  );
}

function Go({ label, target, onGo, className }: { label: string; target: string | null; onGo?: (key: string) => void; className: string }) {
  if (!onGo || !target) return <span className={`${className} inline-block`}>{label}</span>;
  return <button type="button" onClick={() => onGo(target)} className={`${className} underline`}>{label}</button>;
}

const BARS = [96, 88, 93, 64, 90, 48];

function Element({ element: e, first, onGo }: { element: FrameElement; first: number; onGo?: (key: string) => void }) {
  switch (e.kind) {
    case "heading":
      return <p className="text-[20px] font-semibold">{e.text}</p>;
    case "text":
      return <p>{e.text}</p>;
    case "notice":
      return <p className={`rounded border px-3 py-1.5 ${e.tone === "error" ? "border-2 border-ink font-medium" : "border-[#aaa] bg-[#eceae4]"}`}>{e.text}</p>;
    case "field":
      return (
        <div>
          <p className="text-[14px]">{e.label}{e.required && " (required)"}</p>
          <p className={`mt-0.5 min-h-8 rounded border px-2 py-1 ${e.error ? "border-2 border-ink" : "border-[#aaa]"}`}>{e.value}</p>
          {e.error && <p className="mt-0.5 text-[14px] font-medium">{e.error}</p>}
        </div>
      );
    case "table":
      return (
        <table className="w-full border border-[#aaa] text-left text-[14px]">
          <thead><tr>{e.columns.map((c, i) => <th key={i} className="border-b border-[#aaa] px-2 py-1 font-semibold">{c}</th>)}</tr></thead>
          <tbody>{e.rows.map((r, i) => <tr key={i}>{r.map((c, j) => <td key={j} className="border-b border-[#ddd] px-2 py-1">{c}</td>)}</tr>)}</tbody>
        </table>
      );
    case "button":
      return <Go label={e.label} target={e.target} onGo={onGo} className={`rounded border px-3 py-1 text-[15px] ${e.primary ? "border-[#33312c] bg-[#33312c] text-white" : "border-[#777]"}`} />;
    case "menu":
      return (
        <div className="flex flex-wrap items-center gap-3 border-b border-[#aaa] pb-1.5 text-[14px]">
          {e.label && <span className="text-[#6b675e]">{e.label}</span>}
          {e.items.map((i, n) => <Go key={n} label={i.label} target={i.target} onGo={onGo} className="" />)}
        </div>
      );
    case "row":
      return <div className="flex flex-wrap items-center justify-between gap-x-3 rounded border border-[#aaa] px-3 py-1.5"><span className="min-w-0">{e.label}</span><b className="shrink-0 text-[14px] font-semibold">{e.value}</b></div>;
    case "lines":
      return <div className="space-y-2 py-1">{BARS.slice(0, e.count).map((w, i) => <div key={i} className="h-2 rounded bg-[#d3d0c8]" style={{ width: `${w}%` }} />)}</div>;
    case "picture":
      return <div className="grid h-20 place-items-center rounded bg-[#d9d6ce] px-2 text-center text-[13px] text-[#5d594f]">{e.label}</div>;
    case "columns": {
      let from = first;
      return (
        <div className="grid gap-2.5" style={{ gridTemplateColumns: `repeat(${e.columns.length}, minmax(0, 1fr))` }}>
          {e.columns.map((c, i) => {
            const start = from;
            from += pins(c.children).length;
            return (
              <div key={i} className="min-w-0 rounded-md bg-[#eceae4] p-2.5 text-[14px]">
                {c.title && <p className="mb-1.5 font-semibold">{c.title}</p>}
                <Elements elements={c.children} first={start} onGo={onGo} />
              </div>
            );
          })}
        </div>
      );
    }
    case "group":
    case "dialog":
      return (
        <div className={`rounded border p-3 ${e.kind === "dialog" ? "border-2 border-[#33312c] bg-white shadow-lg" : "border-[#aaa]"}`}>
          {e.title && <p className="mb-1.5 font-semibold">{e.title}</p>}
          <Elements elements={e.children} first={first} onGo={onGo} />
        </div>
      );
    case "pin":
      return null;
  }
}
