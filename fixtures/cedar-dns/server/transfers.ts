import { db } from "./db";
import { sendEmail } from "./email";
import type { User } from "./permissions";
import { submitTransfer } from "./registry";

/** Transfer out. Support sends the code by hand, so this only opens a ticket. */
export async function requestAuthCode(user: User, domain: string) {
  await sendEmail("support@cedardns.example", "auth-code-requested", { domain, requestedBy: user.email });
  // Registry rules give us five calendar days to provide the code.
  return { status: "requested", message: "Support will email your transfer code within 5 days." };
}

export async function startTransferIn(user: User, request: { domain: string; authCode: string }) {
  const transfer = await submitTransfer(request.domain, request.authCode);
  return db.transfers.create(user.accountId, request.domain, transfer.id);
}
