import { type FormEvent, useState } from "react";
import { startTransferIn } from "../api";

export function TransferIn() {
  const [domain, setDomain] = useState("");
  const [code, setCode] = useState("");
  const [state, setState] = useState<"idle" | "sent" | "failed">("idle");

  async function submit(event: FormEvent) {
    event.preventDefault();
    try {
      await startTransferIn(domain, code);
      setState("sent");
    } catch {
      setState("failed");
    }
  }

  if (state === "sent") return <main><h1>Transfer started</h1><p>This usually takes five to seven days. Your site and email keep working.</p></main>;
  return (
    <main>
      <h1>Transfer a domain to Cedar</h1>
      <form onSubmit={submit}>
        <label>Domain<input required value={domain} onChange={(e) => setDomain(e.target.value)} /></label>
        <label>Transfer code from your current registrar<input required value={code} onChange={(e) => setCode(e.target.value)} /></label>
        {state === "failed" && <p role="alert">That did not work. Check the code and try again.</p>}
        <button type="submit">Start transfer</button>
      </form>
    </main>
  );
}
