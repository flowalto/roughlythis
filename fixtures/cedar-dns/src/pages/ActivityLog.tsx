import { useEffect, useState } from "react";
import { type Activity, listActivity } from "../api";

const LABELS: Record<string, string> = {
  "dns.updated": "changed a DNS record on",
  "renewal.on": "turned on auto-renew for",
  "renewal.off": "turned off auto-renew for",
};

export function ActivityLog() {
  const [entries, setEntries] = useState<Activity[]>([]);
  useEffect(() => void listActivity().then(setEntries), []);
  return (
    <main>
      <h1>Activity</h1>
      <ul>{entries.map((e) => <li key={e.id}>{e.at}: {e.email} {LABELS[e.action] ?? e.action} {e.domain}</li>)}</ul>
    </main>
  );
}
