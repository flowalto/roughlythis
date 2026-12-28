import { useEffect, useState } from "react";
import { Link } from "react-router";
import { type Domain, listDomains } from "../api";

export function DomainList() {
  const [domains, setDomains] = useState<Domain[]>([]);
  useEffect(() => void listDomains().then(setDomains), []);
  return (
    <main>
      <h1>Your domains</h1>
      <ul>
        {domains.map((d) => (
          <li key={d.name}>
            <Link to={`/domains/${d.name}`}>{d.name}</Link> expires {d.expires}
          </li>
        ))}
      </ul>
      <Link to="/transfer">Transfer a domain to Cedar</Link>
    </main>
  );
}
