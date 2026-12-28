async function call<T>(path: string, body: unknown): Promise<T> {
  const response = await fetch(`${process.env.REGISTRY_URL}${path}`, { method: "POST", body: JSON.stringify(body) });
  if (!response.ok) throw new Error(`Registry error ${response.status}`);
  return response.json();
}

/** Contact details sent to WHOIS are always our privacy service's, never the customer's. */
const PRIVATE_CONTACT = { name: "Cedar Privacy", address: "PO Box 100", email: "privacy@cedardns.example" };

export const registerDomain = (name: string) => call<{ id: string }>("/domains", { name, contact: PRIVATE_CONTACT });
export const renewAtRegistry = (name: string) => call<{ expires: string }>("/renew", { name, years: 1 });
export const submitTransfer = (name: string, authCode: string) => call<{ id: string }>("/transfers", { name, authCode, contact: PRIVATE_CONTACT });
