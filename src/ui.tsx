import { Loader2, X } from "lucide-react";
import { type ButtonHTMLAttributes, Component, type ReactNode, type TextareaHTMLAttributes } from "react";
import Markdown from "react-markdown";

type Tone = "plain" | "brand" | "warn" | "error";
const tones: Record<Tone, string> = {
  plain: "bg-panel text-muted",
  brand: "bg-brand-soft text-ink",
  warn: "bg-warn-soft text-warn",
  error: "bg-error-soft text-error",
};

/** Two tildes: the sign for "approximately". Takes the colour of its text. */
export function Mark({ size = 24 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth={3} strokeLinecap="round" aria-hidden="true">
      <path d="M3 9.2c3-3.4 6-3.4 9 0s6 3.4 9 0" />
      <path d="M3 16.2c3-3.4 6-3.4 9 0s6 3.4 9 0" />
    </svg>
  );
}

export function Button({ primary, small, className = "", ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { primary?: boolean; small?: boolean }) {
  const look = primary ? "bg-brand text-ink hover:brightness-95" : "border border-line bg-white hover:bg-panel";
  return (
    <button
      type="button"
      className={`inline-flex items-center gap-1.5 whitespace-nowrap rounded-md ${small ? "px-2 py-0.5 text-xs" : "px-3 py-1.5 text-[13px]"} font-medium disabled:cursor-not-allowed disabled:opacity-50 ${look} ${className}`}
      {...props}
    />
  );
}

export function Badge({ tone = "plain", children }: { tone?: Tone; children: ReactNode }) {
  return <span className={`inline-block rounded px-1.5 py-0.5 text-xs font-medium ${tones[tone]}`}>{children}</span>;
}

export function Notice({ tone = "warn", children, onDismiss }: { tone?: Tone; children: ReactNode; onDismiss?: () => void }) {
  return (
    <div role={tone === "error" ? "alert" : "status"} className={`flex items-start gap-2 rounded-md px-3 py-2 text-[13px] ${tones[tone]}`}>
      <div className="min-w-0 flex-1">{children}</div>
      {onDismiss && (
        <button type="button" aria-label="Dismiss" onClick={onDismiss} className="mt-0.5 shrink-0">
          <X size={14} />
        </button>
      )}
    </div>
  );
}

export function Area(props: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea {...props} className={`w-full rounded-md border border-line bg-white p-2.5 text-sm ${props.className ?? ""}`} />;
}

export function Section({ title, children, aside }: { title: string; children: ReactNode; aside?: ReactNode }) {
  return (
    <section className="mt-6">
      <div className="mb-1.5 flex items-center justify-between gap-3">
        <h3 className="text-[13px] font-semibold">{title}</h3>
        {aside}
      </div>
      {children}
    </section>
  );
}

export function Page({ title, actions, wide, children }: { title: string; actions?: ReactNode; wide?: boolean; children: ReactNode }) {
  return (
    <div className={`mx-auto px-8 py-6 ${wide ? "max-w-7xl" : "max-w-5xl"}`}>
      <header className="mb-5 flex min-h-9 items-center justify-between gap-4">
        <h1 className="text-xl font-semibold">{title}</h1>
        <div className="flex shrink-0 items-center gap-2">{actions}</div>
      </header>
      {children}
    </div>
  );
}

/** Contains a display failure to one panel. Saved data is untouched by it. */
export class Contained extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="w-full max-w-lg space-y-3 p-6">
        <Notice tone="error">This panel could not be displayed: {this.state.error.message}. Your saved work is safe.</Notice>
        <Button onClick={() => this.setState({ error: null })}>Try again</Button>
      </div>
    );
  }
}

/** Model prose. react-markdown drops raw HTML; links are shown but not followed. */
export function Prose({ children }: { children: string }) {
  return (
    <div className="space-y-2 leading-relaxed [&_code]:rounded [&_code]:bg-panel [&_code]:px-1 [&_li]:ml-4 [&_ol]:list-decimal [&_ul]:list-disc">
      <Markdown components={{ a: ({ children: label, href }) => <span title={href} className="underline">{label}</span>, img: () => null }}>{children}</Markdown>
    </div>
  );
}

type JobView = { running: boolean; step: string; error?: string; dismiss: () => void; cancel: () => void };

export function JobStatus({ job, label }: { job: JobView; label: string }) {
  if (job.error) return <Notice tone="error" onDismiss={job.dismiss}>{job.error}</Notice>;
  if (!job.running) return null;
  return (
    <div role="status" className="flex items-center gap-2 rounded-md bg-brand-soft px-3 py-2 text-[13px]">
      <Loader2 size={14} className="shrink-0 animate-spin" />
      <span className="min-w-0 flex-1 truncate">{label}: {job.step}</span>
      <button type="button" onClick={job.cancel} className="font-medium underline">Cancel</button>
    </div>
  );
}
