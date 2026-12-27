export type RecordType = "A" | "AAAA" | "CNAME" | "MX" | "TXT";
export type DnsRecord = { id: string; type: RecordType; name: string; value: string; priority?: number };
export type Domain = { name: string; expires: string; autoRenew: boolean };
export type Role = "owner" | "viewer";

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
export const setAutoRenew = (domain: string, autoRenew: boolean) =>
  request<Domain>(`/domains/${domain}/renewal`, { method: "PUT", body: JSON.stringify({ autoRenew }) });
