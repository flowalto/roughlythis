import { Hono } from "hono";
import { recordActivity } from "./activity";
import { db } from "./db";
import { publishRecord } from "./nameservers";
import { currentUser, requireOwner } from "./permissions";
import { requestAuthCode, startTransferIn } from "./transfers";

export const api = new Hono().basePath("/api");

api.get("/me/role", async (c) => c.json((await currentUser(c)).role));
api.get("/domains", async (c) => c.json(await db.domains.forAccount((await currentUser(c)).accountId)));
api.get("/domains/:name", async (c) => c.json(await db.domains.get((await currentUser(c)).accountId, c.req.param("name"))));

api.get("/domains/:name/records", async (c) => {
  const user = await currentUser(c);
  return c.json(await db.records.forDomain(user.accountId, c.req.param("name")));
});

// Existing records only. There is no route to create or delete one.
api.put("/domains/:name/records/:id", requireOwner, async (c) => {
  const user = await currentUser(c);
  const record = await db.records.update(user.accountId, c.req.param("name"), c.req.param("id"), await c.req.json());
  await publishRecord(record);
  await recordActivity(user, "dns.updated", c.req.param("name"));
  return c.json(record);
});

api.put("/domains/:name/renewal", async (c) => {
  const user = await currentUser(c);
  const { autoRenew } = await c.req.json<{ autoRenew: boolean }>();
  const domain = await db.domains.setAutoRenew(user.accountId, c.req.param("name"), autoRenew);
  await recordActivity(user, autoRenew ? "renewal.on" : "renewal.off", c.req.param("name"));
  return c.json(domain);
});

api.post("/domains/:name/auth-code", requireOwner, async (c) => c.json(await requestAuthCode(await currentUser(c), c.req.param("name"))));
api.post("/transfers", requireOwner, async (c) => c.json(await startTransferIn(await currentUser(c), await c.req.json())));

api.get("/activity", async (c) => c.json(await db.activity.forAccount((await currentUser(c)).accountId)));
api.get("/team", async (c) => c.json(await db.users.forAccount((await currentUser(c)).accountId)));
api.post("/team", requireOwner, async (c) => c.json(await db.users.invite((await currentUser(c)).accountId, (await c.req.json()).email, "viewer")));
api.get("/billing", requireOwner, async (c) => c.json(await db.billing.forAccount((await currentUser(c)).accountId)));
