const TONE_COUNT = 6;

/** Returns a deterministic 1-2 character monogram for a product name. */
export function productMonogram(seed: string): string {
  const words = seed
    .trim()
    .split(/\s+/)
    .filter((word) => word.length > 0);
  if (words.length === 0) {
    return 'R';
  }
  if (words.length === 1) {
    return words[0].slice(0, 2).toUpperCase();
  }
  return (words[0][0] + words[1][0]).toUpperCase();
}

/** Returns a deterministic visual placeholder class (`rs-visual rs-visual--tone-N`). */
export function productVisualClass(seed: string): string {
  let hash = 0;
  for (let i = 0; i < seed.length; i += 1) {
    hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
  }
  return `rs-visual rs-visual--tone-${hash % TONE_COUNT}`;
}
