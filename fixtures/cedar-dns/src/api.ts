export type RecordType = "A" | "AAAA" | "CNAME" | "MX" | "TXT";
export type DnsRecord = { id: string; type: RecordType; name: string; value: string; priority?: number };
export type Domain = { name: string; expires: string; autoRenew: boolean };
export type Role = "owner" | "viewer";
export type Member = { id: string; email: string; role: Role };
export type Activity = { id: string; email: string; action: string; domain: string; at: string };
export type Billing = { card: { brand: string; last4: string; expires: string }; receipts: { id: string; date: string; amount: string }[] };

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`/api${path}`, init);
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

export const listDomains = () => request<Domain[]>("/domains");
export const getDomain = (name: string) => request<Domain>(`/domains/${name}`);
export const getRole = () => request<Role>("/me/role");
export const listRecords = (domain: string) => request<DnsRecord[]>(`/domains/${domain}/records`);
export const saveRecord = (domain: string, record: DnsRecord) =>
  request<DnsRecord>(`/domains/${domain}/records/${record.id}`, { method: "PUT", body: JSON.stringify(record) });
export const listTeam = () => request<Member[]>("/team");
export const inviteViewer = (email: string) => request<Member>("/team", { method: "POST", body: JSON.stringify({ email }) });
export const listActivity = () => request<Activity[]>("/activity");
export const getBilling = () => request<Billing>("/billing");
export const requestAuthCode = (domain: string) => request<{ message: string }>(`/domains/${domain}/auth-code`, { method: "POST" });
export const startTransferIn = (domain: string, authCode: string) =>
  request<{ id: string }>("/transfers", { method: "POST", body: JSON.stringify({ domain, authCode }) });
export const setAutoRenew = (domain: string, autoRenew: boolean) =>
  request<Domain>(`/domains/${domain}/renewal`, { method: "PUT", body: JSON.stringify({ autoRenew }) });
