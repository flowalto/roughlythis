import { db } from "./db";
import type { User } from "./permissions";

export type Action = "dns.updated" | "renewal.on" | "renewal.off";

export async function recordActivity(user: User, action: Action, domain: string) {
  await db.activity.add({ accountId: user.accountId, userId: user.id, email: user.email, action, domain, at: new Date() });
}
