import type { Delivery, LineShape, SilenceKind, TimelineBeat } from "./parse";

export const CUE_MIME = "application/x-kural-cue";

export type CuePayload =
  | { type: "silence"; tag: SilenceKind }
  | { type: "delivery"; tag: Delivery }
  | { type: "shape"; tag: LineShape };

export const SILENCE_MS: Record<SilenceKind, number> = {
  beat: 250,
  pause: 400,
  breath: 550,
  long: 900,
};

export const SILENCE_CUES: SilenceKind[] = ["beat", "pause", "breath", "long"];
export const DELIVERY_CUES: Delivery[] = [
  "normal",
  "excited",
  "calm",
  "firm",
  "warm",
  "quiet",
  "urgent",
];
export const SHAPE_CUES: LineShape[] = ["plain", "question", "stress", "aside"];

export type ScriptToken =
  | { id: string; kind: "text"; text: string }
  | {
      id: string;
      kind: "cue";
      cueType: CuePayload["type"];
      tag: string;
    };

let tokenId = 0;
function nextTokenId(prefix: string): string {
  tokenId += 1;
  return `${prefix}-${tokenId}-${Date.now()}`;
}

const SILENCE_SET = new Set<string>(SILENCE_CUES);
const DELIVERY_SET = new Set<string>(DELIVERY_CUES);
const SHAPE_SET = new Set<string>(SHAPE_CUES);

export function isCuePayload(value: unknown): value is CuePayload {
  if (!value || typeof value !== "object") return false;
  const item = value as Partial<CuePayload>;
  if (item.type === "silence" && typeof item.tag === "string" && SILENCE_SET.has(item.tag)) {
    return true;
  }
  if (item.type === "delivery" && typeof item.tag === "string" && DELIVERY_SET.has(item.tag)) {
    return true;
  }
  if (item.type === "shape" && typeof item.tag === "string" && SHAPE_SET.has(item.tag)) {
    return true;
  }
  return false;
}

type DragLike = {
  dataTransfer: DataTransfer | null;
};

export function readCuePayload(event: DragLike): CuePayload | null {
  const raw = event.dataTransfer?.getData(CUE_MIME) || event.dataTransfer?.getData("text/plain");
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as unknown;
    return isCuePayload(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

export function writeCuePayload(event: DragLike, payload: CuePayload): void {
  const json = JSON.stringify(payload);
  event.dataTransfer?.setData(CUE_MIME, json);
  event.dataTransfer?.setData("text/plain", json);
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "copy";
  }
}

export function cueLabelKey(tag: string): string {
  return `cues.${tag}`;
}

export function makeSilenceBeat(tag: SilenceKind): TimelineBeat {
  return {
    id: nextTokenId("silence"),
    kind: "silence",
    silence: tag,
    millis: SILENCE_MS[tag],
  };
}

export function insertCueIntoBeats(
  beats: TimelineBeat[],
  index: number,
  payload: CuePayload,
): TimelineBeat[] {
  const at = Math.max(0, Math.min(index, beats.length));
  if (payload.type === "silence") {
    const next = [...beats];
    next.splice(at, 0, makeSilenceBeat(payload.tag));
    return next;
  }

  const next = beats.map((beat) => ({ ...beat }));
  const target =
    next.slice(at).find((beat) => beat.kind === "speak") ??
    next
      .slice(0, at)
      .reverse()
      .find((beat) => beat.kind === "speak");

  if (target && target.kind === "speak") {
    if (payload.type === "delivery") target.delivery = payload.tag;
    if (payload.type === "shape") target.shape = payload.tag;
    return next;
  }

  next.splice(at, 0, {
    id: nextTokenId("speak"),
    kind: "speak",
    text: "",
    delivery: payload.type === "delivery" ? payload.tag : "normal",
    shape: payload.type === "shape" ? payload.tag : "plain",
  });
  return next;
}

export function parseTokens(text: string): ScriptToken[] {
  tokenId = 0;
  const tokens: ScriptToken[] = [];
  const re = /\[([a-zA-Z_]+)\]/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text))) {
    if (match.index > last) {
      tokens.push({
        id: nextTokenId("text"),
        kind: "text",
        text: text.slice(last, match.index),
      });
    }
    const tag = match[1].toLowerCase();
    last = match.index + match[0].length;
    if (SILENCE_SET.has(tag)) {
      tokens.push({ id: nextTokenId("cue"), kind: "cue", cueType: "silence", tag });
      continue;
    }
    if (DELIVERY_SET.has(tag)) {
      tokens.push({ id: nextTokenId("cue"), kind: "cue", cueType: "delivery", tag });
      continue;
    }
    if (SHAPE_SET.has(tag)) {
      tokens.push({ id: nextTokenId("cue"), kind: "cue", cueType: "shape", tag });
      continue;
    }
    tokens.push({
      id: nextTokenId("text"),
      kind: "text",
      text: match[0],
    });
  }
  if (last < text.length) {
    tokens.push({
      id: nextTokenId("text"),
      kind: "text",
      text: text.slice(last),
    });
  }
  if (tokens.length === 0) {
    tokens.push({ id: nextTokenId("text"), kind: "text", text: "" });
  }
  // Callers that need caret slots should run ensureEditableTokens().
  return tokens;
}

/** Keep trailing spaces while editing so typing / caret feel natural. */
export function serializeTokens(tokens: ScriptToken[]): string {
  let out = "";
  for (const token of tokens) {
    if (token.kind === "cue") {
      if (out.length > 0 && !/\s$/.test(out)) out += " ";
      out += `[${token.tag}]`;
      if (!out.endsWith(" ")) out += " ";
    } else {
      out += token.text;
    }
  }
  return out.replace(/[ \t]{2,}/g, " ");
}

export function ensureEditableTokens(tokens: ScriptToken[]): ScriptToken[] {
  let next = tokens.length > 0 ? [...tokens] : [];
  if (next.length === 0 || next[0].kind === "cue") {
    next = [{ id: nextTokenId("text"), kind: "text", text: "" }, ...next];
  }
  if (next[next.length - 1].kind === "cue") {
    next = [...next, { id: nextTokenId("text"), kind: "text", text: "" }];
  }
  // Keep an empty text slot between adjacent cues for caret placement.
  const withGaps: ScriptToken[] = [];
  for (let index = 0; index < next.length; index += 1) {
    const token = next[index];
    withGaps.push(token);
    const following = next[index + 1];
    if (token.kind === "cue" && following?.kind === "cue") {
      withGaps.push({ id: nextTokenId("text"), kind: "text", text: "" });
    }
  }
  return withGaps;
}

export function insertCueIntoTokens(
  tokens: ScriptToken[],
  index: number,
  payload: CuePayload,
): ScriptToken[] {
  const at = Math.max(0, Math.min(index, tokens.length));
  const next = [...tokens];
  next.splice(at, 0, {
    id: nextTokenId("cue"),
    kind: "cue",
    cueType: payload.type,
    tag: payload.tag,
  });
  return ensureEditableTokens(next);
}

export function removeToken(tokens: ScriptToken[], id: string): ScriptToken[] {
  const next = tokens.filter((token) => token.id !== id);
  return ensureEditableTokens(
    next.length > 0 ? next : [{ id: nextTokenId("text"), kind: "text", text: "" }],
  );
}

export function splitTextTokenAt(
  tokens: ScriptToken[],
  tokenId: string,
  caret: number,
  payload: CuePayload,
): ScriptToken[] {
  const index = tokens.findIndex((token) => token.id === tokenId);
  if (index < 0) return insertCueIntoTokens(tokens, tokens.length, payload);
  const token = tokens[index];
  if (token.kind !== "text") return insertCueIntoTokens(tokens, index + 1, payload);
  const left = token.text.slice(0, Math.max(0, caret));
  const right = token.text.slice(Math.max(0, caret));
  const next = [...tokens];
  next.splice(
    index,
    1,
    { id: token.id, kind: "text", text: left },
    {
      id: nextTokenId("cue"),
      kind: "cue",
      cueType: payload.type,
      tag: payload.tag,
    },
    { id: nextTokenId("text"), kind: "text", text: right },
  );
  return ensureEditableTokens(next);
}
