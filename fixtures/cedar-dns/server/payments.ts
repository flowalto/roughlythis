import Stripe from "stripe";

const stripe = new Stripe(process.env.STRIPE_KEY ?? "");

export async function chargeCard(customer: string, amount: number): Promise<{ ok: boolean; reason?: string }> {
  try {
    await stripe.paymentIntents.create({ customer, amount, currency: "usd", confirm: true, off_session: true });
    return { ok: true };
  } catch (e) {
    return { ok: false, reason: e instanceof Error ? e.message : "declined" };
  }
}
