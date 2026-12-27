import { useEffect, useState } from "react";
import { Link, useParams } from "react-router";
import { type Domain, getDomain } from "../api";

export function DomainDetail() {
  const { domain = "" } = useParams();
  const [details, setDetails] = useState<Domain>();
  useEffect(() => void getDomain(domain).then(setDetails), [domain]);
  return (
    <main>
      <h1>{domain}</h1>
      <p>Expires {details?.expires}</p>
      <p>Auto-renew is {details?.autoRenew ? "on" : "off"}</p>
      <Link to={`/domains/${domain}/dns`}>Manage DNS records</Link>
      <Link to={`/domains/${domain}/renewal`}>Renewal settings</Link>
    </main>
  );
}
