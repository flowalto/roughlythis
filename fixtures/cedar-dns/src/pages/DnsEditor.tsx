import { type FormEvent, useEffect, useState } from "react";
import { useParams } from "react-router";
import { type DnsRecord, type RecordType, type Role, getRole, listRecords, saveRecord } from "../api";

const TYPES: RecordType[] = ["A", "AAAA", "CNAME", "MX", "TXT"];

function problemWith(record: DnsRecord): string | undefined {
  if (!record.value.trim()) return "Enter a value.";
  if (record.type === "MX" && !/^[a-z0-9.-]+\.[a-z]{2,}\.?$/i.test(record.value)) {
    return "An MX value must be a mail server name, such as mail.example.com.";
  }
}

export function DnsEditor() {
  const { domain = "" } = useParams();
  const [role, setRole] = useState<Role>("viewer");
  const [records, setRecords] = useState<DnsRecord[]>([]);
  const [draft, setDraft] = useState<DnsRecord>();
  const [error, setError] = useState<string>();

  useEffect(() => void getRole().then(setRole), []);
  useEffect(() => void listRecords(domain).then(setRecords), [domain]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!draft) return;
    const problem = problemWith(draft);
    setError(problem);
    if (problem) return; // the draft stays on screen
    const saved = await saveRecord(domain, draft);
    setRecords(records.map((r) => (r.id === saved.id ? saved : r)));
    setDraft(undefined);
  }

  return (
    <main>
      <h1>DNS records for {domain}</h1>
      <table>
        <thead>
          <tr><th>Type</th><th>Name</th><th>Value</th><th /></tr>
        </thead>
        <tbody>
          {records.map((r) => (
            <tr key={r.id}>
              <td>{r.type}</td><td>{r.name}</td><td>{r.value}</td>
              <td>{role === "owner" && <button onClick={() => setDraft(r)}>Edit</button>}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {draft && (
        <form onSubmit={submit}>
          <label>Type
            <select value={draft.type} onChange={(e) => setDraft({ ...draft, type: e.target.value as RecordType })}>
              {TYPES.map((t) => <option key={t}>{t}</option>)}
            </select>
          </label>
          <label>Value
            <input required value={draft.value} onChange={(e) => setDraft({ ...draft, value: e.target.value })} />
          </label>
          {draft.type === "MX" && (
            <label>Priority
              <input type="number" value={draft.priority ?? 10} onChange={(e) => setDraft({ ...draft, priority: Number(e.target.value) })} />
            </label>
          )}
          {error && <p role="alert">{error}</p>}
          <button type="submit">Save record</button>
          <button type="button" onClick={() => setDraft(undefined)}>Cancel</button>
        </form>
      )}
    </main>
  );
}
