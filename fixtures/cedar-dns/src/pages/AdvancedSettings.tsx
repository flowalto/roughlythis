import { useEffect, useState } from "react";
import { Link } from "react-router";
import { type Domain, listDomains } from "../api";

export function AdvancedSettings() {
  const [domains, setDomains] = useState<Domain[]>([]);
  useEffect(() => void listDomains().then(setDomains), []);
  return (
    <main>
      <h1>Advanced settings</h1>
      <h2>Zone files</h2>
      <ul>
        {domains.map((d) => (
          <li key={d.name}>
            <Link to={`/domains/${d.name}/dns`}>{d.name} zone</Link>
          </li>
        ))}
      </ul>
      <h2>Leaving Cedar</h2>
      <ul>
        {domains.map((d) => (
          <li key={d.name}>
            <Link to={`/domains/${d.name}/transfer`}>Transfer {d.name} away</Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
