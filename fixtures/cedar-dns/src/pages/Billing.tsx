import { useEffect, useState } from "react";
import { type Billing as Details, getBilling } from "../api";

export function Billing() {
  const [billing, setBilling] = useState<Details>();
  useEffect(() => void getBilling().then(setBilling), []);
  if (!billing) return null;
  return (
    <main>
      <h1>Billing</h1>
      <p>{billing.card.brand} ending {billing.card.last4}, expires {billing.card.expires}</p>
      <a href="mailto:support@cedardns.example?subject=Update my card">Email us to change your card</a>
      <h2>Receipts</h2>
      <ul>{billing.receipts.map((r) => <li key={r.id}>{r.date}: {r.amount}</li>)}</ul>
    </main>
  );
}
