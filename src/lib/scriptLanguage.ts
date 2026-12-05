export type ScriptLanguageCode = "ta" | "hi" | "kn" | "ml" | "te";

const RANGES: Array<[number, number, ScriptLanguageCode]> = [
  [0x0b80, 0x0bff, "ta"],
  [0x0900, 0x097f, "hi"],
  [0xa8e0, 0xa8ff, "hi"],
  [0x0c80, 0x0cff, "kn"],
  [0x0d00, 0x0d7f, "ml"],
  [0x0c00, 0x0c7f, "te"],
];

/** The language whose script has the most letters in `text`, or null (matches the engine). */
export function detectScriptLanguage(text: string): ScriptLanguageCode | null {
  const counts: Record<ScriptLanguageCode, number> = { ta: 0, hi: 0, kn: 0, ml: 0, te: 0 };
  for (const char of text) {
    const code = char.codePointAt(0) ?? 0;
    const hit = RANGES.find(([from, to]) => code >= from && code <= to);
    if (hit) counts[hit[2]] += 1;
  }
  let best: ScriptLanguageCode | null = null;
  for (const language of ["ta", "hi", "kn", "ml", "te"] as const) {
    if (counts[language] > (best ? counts[best] : 0)) best = language;
  }
  return best;
}
