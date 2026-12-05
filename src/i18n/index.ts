import en from "./en.json";
import hi from "./hi.json";
import kn from "./kn.json";
import ml from "./ml.json";
import ta from "./ta.json";
import te from "./te.json";

export type Language = "en" | "ta" | "hi" | "kn" | "ml" | "te";

const catalogs = { en, ta, hi, kn, ml, te };

export function translate(
  language: Language,
  path: string,
  vars?: Record<string, string | number>,
): string {
  const lookup = (catalog: Record<string, unknown>) =>
    path.split(".").reduce<unknown>((node, key) => {
      if (node && typeof node === "object") {
        return (node as Record<string, unknown>)[key];
      }
      return undefined;
    }, catalog);
  const primary = lookup(catalogs[language] as Record<string, unknown>);
  const fallback = language === "en" ? undefined : lookup(en as Record<string, unknown>);
  let text = typeof primary === "string" ? primary : typeof fallback === "string" ? fallback : path;
  if (vars) {
    for (const [key, replacement] of Object.entries(vars)) {
      text = text.replace(`{${key}}`, String(replacement));
    }
  }
  return text;
}

export function estimateChunks(text: string): number {
  const clean = text.normalize("NFC").replace(/[^\S\n]+/g, " ").trim();
  if (!clean) return 0;
  const sentences = clean
    .split(/(?<=[.?!।\n])/)
    .map((part) => part.trim())
    .filter(Boolean);
  const pieces: string[] = [];
  for (const sentence of sentences) {
    let rest = sentence;
    while ([...rest].length > 180) {
      const head = [...rest].slice(0, 180).join("");
      const boundary = Math.max(head.lastIndexOf(","), head.lastIndexOf(";"), head.lastIndexOf(" "));
      const cut = boundary > 0 ? boundary + 1 : 180;
      pieces.push([...rest].slice(0, cut).join("").trim());
      rest = [...rest].slice(cut).join("").trim();
    }
    if (rest) pieces.push(rest);
  }
  const merged: string[] = [];
  let index = 0;
  while (index < pieces.length) {
    let current = pieces[index] ?? "";
    index += 1;
    while (index < pieces.length && [...current].length < 25) {
      const next = pieces[index] ?? "";
      if ([...current].length + 1 + [...next].length <= 180) {
        current = `${current} ${next}`.trim();
        index += 1;
      } else {
        break;
      }
    }
    if (current) merged.push(current);
  }
  return merged.length;
}
