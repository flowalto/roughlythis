import type { Context, Next } from "hono";
import { db } from "./db";

export type User = { id: string; accountId: string; email: string; role: "owner" | "viewer" };

export async function currentUser(c: Context): Promise<User> {
  const user = await db.users.bySession(c.req.header("cookie") ?? "");
  if (!user) throw new Error("Not signed in");
  return user;
}

export async function requireOwner(c: Context, next: Next) {
  if ((await currentUser(c)).role !== "owner") return c.text("Only an owner can do this.", 403);
  await next();
}
