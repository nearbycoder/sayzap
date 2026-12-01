/**
 * Cost-and-billing-model comparison (docs/brand.md, checked Nov 30, 2026).
 * Compares published individual-plan costs only — no claims about features,
 * accuracy or privacy of other products.
 *
 * For N months of use:
 *   low  = cheapest listed billing option covering N months
 *   high = paying month-to-month (for Sayzap: always $0)
 */
export interface BillingOption {
  label: string;
  cost: (months: number) => number;
}
export interface Plan {
  id: 'sayzap' | 'wispr' | 'superwhisper';
  name: string;
  billing: string;
  source?: { label: string; url: string };
  options: BillingOption[];
  /** The option that defines the high end (month-to-month). */
  monthly?: BillingOption;
}

const r2 = (n: number) => Math.round(n * 100) / 100;

const wisprMonthly: BillingOption = { label: 'monthly', cost: (m) => r2(15 * m) };
const swMonthly: BillingOption = { label: 'monthly', cost: (m) => r2(8.49 * m) };

export const PLANS: Plan[] = [
  {
    id: 'sayzap',
    name: 'Sayzap',
    billing: '$0 forever · Free & open source (MIT)',
    options: [{ label: 'MIT open source', cost: () => 0 }],
  },
  {
    id: 'wispr',
    name: 'Wispr Flow Pro',
    billing: '$15/mo monthly, or $144/yr billed annually',
    source: { label: 'wisprflow.ai', url: 'https://wisprflow.ai/pricing' },
    options: [wisprMonthly, { label: 'annual', cost: (m) => r2(144 * Math.ceil(m / 12)) }],
    monthly: wisprMonthly,
  },
  {
    id: 'superwhisper',
    name: 'Superwhisper Pro',
    billing: '$8.49/mo, $84.99/yr, or $249.99 one-time',
    source: { label: 'superwhisper.com', url: 'https://superwhisper.com' },
    options: [
      swMonthly,
      { label: 'annual', cost: (m) => r2(84.99 * Math.ceil(m / 12)) },
      { label: 'one-time', cost: () => 249.99 },
    ],
    monthly: swMonthly,
  },
];

export function planRange(plan: Plan, months: number): { low: number; high: number } {
  const low = Math.min(...plan.options.map((o) => o.cost(months)));
  const high = plan.monthly ? Math.max(low, plan.monthly.cost(months)) : low;
  return { low, high };
}

export function usd(n: number): string {
  return Number.isInteger(n) ? `$${n}` : `$${n.toFixed(2)}`;
}

/** Fixed axis maximum so bars visibly grow as the months slider moves. */
export const AXIS_MAX = 560;
export const AXIS_TICKS = [0, 100, 200, 300, 400, 500];
