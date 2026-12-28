import { useState } from "react";
import { useParams } from "react-router";
import { requestAuthCode } from "../api";

export function TransferOut() {
  const { domain = "" } = useParams();
  const [message, setMessage] = useState<string>();
  return (
    <main>
      <h1>Transfer {domain} to another registrar</h1>
      <p>You will need a transfer code. Our support team sends these by email.</p>
      {message ? <p>{message}</p> : <button onClick={() => void requestAuthCode(domain).then((r) => setMessage(r.message))}>Request transfer code</button>}
    </main>
  );
}
