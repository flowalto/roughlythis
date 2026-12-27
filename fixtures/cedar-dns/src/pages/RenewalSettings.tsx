import { useEffect, useState } from "react";
import { useParams } from "react-router";
import { getDomain, setAutoRenew } from "../api";

export function RenewalSettings() {
  const { domain = "" } = useParams();
  const [autoRenew, setValue] = useState(true);
  useEffect(() => void getDomain(domain).then((d) => setValue(d.autoRenew)), [domain]);
  return (
    <main>
      <h1>Renewal for {domain}</h1>
      <label>
        <input
          type="checkbox"
          checked={autoRenew}
          onChange={(e) => {
            setValue(e.target.checked);
            void setAutoRenew(domain, e.target.checked);
          }}
        />
        Renew this domain automatically
      </label>
    </main>
  );
}
