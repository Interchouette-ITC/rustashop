/** Parses a decimal major-unit price string (e.g. "19.90") into integer minor units. */
export function parsePriceToMinor(raw: string): number | null {
  const cleaned = raw.trim().replace(",", ".");
  if (!/^\d+(?:\.\d{1,2})?$/.test(cleaned)) {
    return null;
  }
  const [whole, frac = ""] = cleaned.split(".");
  const cents = (frac + "00").slice(0, 2);
  const value = Number.parseInt(whole, 10) * 100 + Number.parseInt(cents, 10);
  return Number.isSafeInteger(value) && value >= 0 ? value : null;
}

/** Formats integer minor units as a two-decimal string (e.g. 1990 -> "19.90"). */
export function formatMinorToPrice(minor: number): string {
  const whole = Math.floor(minor / 100);
  const cents = Math.abs(minor % 100)
    .toString()
    .padStart(2, "0");
  return `${whole}.${cents}`;
}
