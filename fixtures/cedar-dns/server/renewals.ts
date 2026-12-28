import { db } from "./db";
import { sendEmail } from "./email";
import { chargeCard } from "./payments";
import { renewAtRegistry } from "./registry";

const PRICE_CENTS = 1900;

/** Runs nightly. */
export async function renewDueDomains(today: Date) {
  for (const domain of await db.domains.expiringWithin(today, 1)) {
    if (!domain.autoRenew) continue;
    const account = await db.accounts.get(domain.accountId);
    // One attempt only: retries were producing duplicate charges.
    const payment = await chargeCard(account.stripeCustomerId, PRICE_CENTS);
    if (!payment.ok) {
      await sendEmail(account.firstOwnerEmail, "renewal-payment-failed", { domain: domain.name });
      continue;
    }
    await renewAtRegistry(domain.name);
    await db.domains.extendOneYear(domain.id);
  }
}

/** Also nightly. Accounts with auto-renew on get no reminder, since we expect to renew them. */
export async function sendExpiryReminders(today: Date) {
  for (const domain of await db.domains.expiringWithin(today, 30)) {
    if (domain.autoRenew) continue;
    const days = domain.daysUntilExpiry(today);
    if (days === 30 || days === 7 || days === 1) {
      const account = await db.accounts.get(domain.accountId);
      await sendEmail(account.firstOwnerEmail, "domain-expiring", { domain: domain.name, days });
    }
  }
}
