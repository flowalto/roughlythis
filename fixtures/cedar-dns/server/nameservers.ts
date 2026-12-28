import type { DnsRecord } from "../src/api";

const TTL_SECONDS = 3600;

/** Live on our nameservers within seconds. Other resolvers may hold the old value until the TTL runs out. */
export async function publishRecord(record: DnsRecord) {
  const response = await fetch(`${process.env.NAMESERVER_URL}/records/${record.id}`, {
    method: "PUT",
    body: JSON.stringify({ ...record, ttl: TTL_SECONDS }),
  });
  if (!response.ok) throw new Error("The nameserver did not accept the record");
}
