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

/** Inline icons shown in the script for each pause. Stroke uses currentColor. */
export const SILENCE_GLYPH: Record<SilenceKind, string> = {
  beat: `<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2.4" fill="currentColor"/></svg>`,
  pause: `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5.5 3.5v9M10.5 3.5v9" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>`,
  breath: `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 6.2c1.6 0 1.6 3.6 3.2 3.6S7.3 6.2 8.9 6.2s1.6 3.6 3.2 3.6" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M3 10.6c1.4 0 1.4 2.2 2.8 2.2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>`,
  long: `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.2v7.6M8 3.2v9.6M13 4.2v7.6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>`,
};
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

export type MarkAttrs = {
  delivery?: Delivery;
  shape?: LineShape;
};

export type DocNode =
  | { id: string; kind: "text"; text: string; marks?: MarkAttrs }
  | { id: string; kind: "silence"; tag: SilenceKind };

/** @deprecated chip-era token; kept for migrate helpers */
export type ScriptToken =
  | { id: string; kind: "text"; text: string }
  | {
      id: string;
      kind: "cue";
      cueType: CuePayload["type"];
      tag: string;
    };

let nodeId = 0;
function nextId(prefix: string): string {
  nodeId += 1;
  return `${prefix}-${nodeId}-${Date.now().toString(36)}`;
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

function marksEqual(a?: MarkAttrs, b?: MarkAttrs): boolean {
  return (a?.delivery ?? "normal") === (b?.delivery ?? "normal") && (a?.shape ?? "plain") === (b?.shape ?? "plain");
}

function cleanMarks(marks?: MarkAttrs): MarkAttrs | undefined {
  if (!marks) return undefined;
  const delivery = marks.delivery && marks.delivery !== "normal" ? marks.delivery : undefined;
  const shape = marks.shape && marks.shape !== "plain" ? marks.shape : undefined;
  if (!delivery && !shape) return undefined;
  return { ...(delivery ? { delivery } : {}), ...(shape ? { shape } : {}) };
}

export function normalizeDoc(nodes: DocNode[]): DocNode[] {
  const out: DocNode[] = [];
  for (const node of nodes) {
    if (node.kind === "silence") {
      out.push(node);
      continue;
    }
    if (!node.text) continue;
    const marks = cleanMarks(node.marks);
    const prev = out[out.length - 1];
    if (prev?.kind === "text" && marksEqual(prev.marks, marks)) {
      prev.text += node.text;
    } else {
      out.push({ id: node.id || nextId("text"), kind: "text", text: node.text, marks });
    }
  }
  if (out.length === 0) {
    out.push({ id: nextId("text"), kind: "text", text: "" });
  }
  return out;
}

export function emptyDoc(): DocNode[] {
  return [{ id: nextId("text"), kind: "text", text: "" }];
}

/** Plain character length (silence counts as 1 placeholder char). */
export function docCharLength(nodes: DocNode[]): number {
  let len = 0;
  for (const node of nodes) {
    len += node.kind === "silence" ? 1 : node.text.length;
  }
  return len;
}

export function plainTextFromDoc(nodes: DocNode[]): string {
  return nodes.map((node) => (node.kind === "silence" ? " " : node.text)).join("");
}

function openMarkTag(marks: MarkAttrs): string {
  const parts: string[] = [];
  if (marks.delivery && marks.delivery !== "normal") parts.push(`delivery:${marks.delivery}`);
  if (marks.shape && marks.shape !== "plain") parts.push(`shape:${marks.shape}`);
  return `{|${parts.join(";")}|}`;
}

/** Serialize document to wire markup for storage / Rust harness. */
export function serializeDoc(nodes: DocNode[]): string {
  let out = "";
  for (const node of normalizeDoc(nodes)) {
    if (node.kind === "silence") {
      out += `{|silence:${node.tag}|}`;
      continue;
    }
    const marks = cleanMarks(node.marks);
    if (!marks) {
      out += node.text;
    } else {
      out += `${openMarkTag(marks)}${node.text}{|/|}`;
    }
  }
  return out;
}

function parseMarkAttrs(body: string): MarkAttrs | "silence" | null {
  const trimmed = body.trim().toLowerCase();
  if (!trimmed) return null;
  if (trimmed === "/") return null;
  if (trimmed.startsWith("silence:")) {
    const tag = trimmed.slice("silence:".length);
    return SILENCE_SET.has(tag) ? "silence" : null;
  }
  const marks: MarkAttrs = {};
  for (const part of trimmed.split(";")) {
    const [key, value] = part.split(":").map((item) => item.trim());
    if (key === "delivery" && value && DELIVERY_SET.has(value)) {
      marks.delivery = value as Delivery;
    }
    if (key === "shape" && value && SHAPE_SET.has(value)) {
      marks.shape = value as LineShape;
    }
    if (key === "silence" && value && SILENCE_SET.has(value)) {
      return "silence";
    }
  }
  return cleanMarks(marks) ?? null;
}

/** Parse wire markup (and migrate legacy [tag] drafts). */
export function parseDoc(text: string): DocNode[] {
  nodeId = 0;
  const source = migrateLegacyTags(text);
  const nodes: DocNode[] = [];
  const re = /\{\|([^|]*)\|\}/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let openMarks: MarkAttrs | undefined;

  const pushText = (chunk: string, marks?: MarkAttrs) => {
    if (!chunk) return;
    nodes.push({ id: nextId("text"), kind: "text", text: chunk, marks: cleanMarks(marks) });
  };

  while ((match = re.exec(source))) {
    const before = source.slice(last, match.index);
    pushText(before, openMarks);
    last = match.index + match[0].length;
    const body = match[1].trim();
    if (body === "/") {
      openMarks = undefined;
      continue;
    }
    if (body.toLowerCase().startsWith("silence:")) {
      const tag = body.slice("silence:".length).trim().toLowerCase();
      if (SILENCE_SET.has(tag)) {
        openMarks = undefined;
        nodes.push({ id: nextId("silence"), kind: "silence", tag: tag as SilenceKind });
      } else {
        pushText(match[0], openMarks);
      }
      continue;
    }
    const attrs = parseMarkAttrs(body);
    if (attrs && attrs !== "silence") {
      openMarks = attrs;
    } else {
      pushText(match[0], openMarks);
    }
  }
  pushText(source.slice(last), openMarks);
  return normalizeDoc(nodes);
}

/**
 * Convert legacy sticky [tag] drafts into span markup.
 * Silence tags become `{|silence:tag|}`; delivery/shape wrap following text until next cue.
 */
export function migrateLegacyTags(text: string): string {
  if (!text.includes("[") || text.includes("{|")) return text;
  const re = /\[([a-zA-Z_]+)\]/g;
  let out = "";
  let last = 0;
  let open: MarkAttrs | undefined;
  let match: RegExpExecArray | null;

  const close = () => {
    if (open) {
      out += "{|/|}";
      open = undefined;
    }
  };

  while ((match = re.exec(text))) {
    const chunk = text.slice(last, match.index);
    out += chunk;
    last = match.index + match[0].length;
    const tag = match[1].toLowerCase();
    if (SILENCE_SET.has(tag)) {
      close();
      out += `{|silence:${tag}|}`;
      continue;
    }
    if (DELIVERY_SET.has(tag) || SHAPE_SET.has(tag)) {
      const next: MarkAttrs = { ...(open ?? {}) };
      if (DELIVERY_SET.has(tag)) {
        if (tag === "normal") delete next.delivery;
        else next.delivery = tag as Delivery;
      }
      if (SHAPE_SET.has(tag)) {
        if (tag === "plain") delete next.shape;
        else next.shape = tag as LineShape;
      }
      close();
      const cleaned = cleanMarks(next);
      if (cleaned) {
        out += openMarkTag(cleaned);
        open = cleaned;
      }
      continue;
    }
    out += match[0];
  }
  out += text.slice(last);
  close();
  return out;
}

function splitDocAt(nodes: DocNode[], offset: number): { left: DocNode[]; right: DocNode[] } {
  const left: DocNode[] = [];
  const right: DocNode[] = [];
  let remaining = Math.max(0, offset);
  let mode: "left" | "right" = "left";

  for (const node of nodes) {
    if (mode === "right") {
      right.push({ ...node, id: nextId(node.kind) });
      continue;
    }
    if (node.kind === "silence") {
      if (remaining <= 0) {
        mode = "right";
        right.push({ ...node, id: nextId("silence") });
      } else if (remaining === 1) {
        left.push(node);
        mode = "right";
        remaining = 0;
      } else {
        left.push(node);
        remaining -= 1;
      }
      continue;
    }
    if (remaining >= node.text.length) {
      left.push(node);
      remaining -= node.text.length;
      continue;
    }
    if (remaining <= 0) {
      mode = "right";
      right.push({ ...node, id: nextId("text") });
      continue;
    }
    left.push({
      id: node.id,
      kind: "text",
      text: node.text.slice(0, remaining),
      marks: node.marks,
    });
    right.push({
      id: nextId("text"),
      kind: "text",
      text: node.text.slice(remaining),
      marks: node.marks,
    });
    mode = "right";
    remaining = 0;
  }
  return { left: normalizeDoc(left), right: normalizeDoc(right) };
}

function sliceDoc(nodes: DocNode[], start: number, end: number): DocNode[] {
  const { right } = splitDocAt(nodes, start);
  const { left } = splitDocAt(right, Math.max(0, end - start));
  return left;
}

/** Apply delivery/shape mark to [start, end) character range. */
export function applyMarkToRange(
  nodes: DocNode[],
  start: number,
  end: number,
  payload: Extract<CuePayload, { type: "delivery" | "shape" }>,
): DocNode[] {
  const from = Math.max(0, Math.min(start, end));
  const to = Math.max(0, Math.max(start, end));
  if (from === to) return nodes;

  const before = splitDocAt(nodes, from).left;
  const middle = sliceDoc(nodes, from, to).map((node) => {
    if (node.kind !== "text") return node;
    const marks = { ...(node.marks ?? {}) };
    if (payload.type === "delivery") {
      if (payload.tag === "normal") delete marks.delivery;
      else marks.delivery = payload.tag;
    } else {
      if (payload.tag === "plain") delete marks.shape;
      else marks.shape = payload.tag;
    }
    return { ...node, id: nextId("text"), marks: cleanMarks(marks) };
  });
  const after = splitDocAt(nodes, to).right;
  return normalizeDoc([...before, ...middle, ...after]);
}

export function clearMarksInRange(nodes: DocNode[], start: number, end: number): DocNode[] {
  const from = Math.max(0, Math.min(start, end));
  const to = Math.max(0, Math.max(start, end));
  if (from === to) return nodes;
  const before = splitDocAt(nodes, from).left;
  const middle = sliceDoc(nodes, from, to).map((node) =>
    node.kind === "text" ? { ...node, id: nextId("text"), marks: undefined } : node,
  );
  const after = splitDocAt(nodes, to).right;
  return normalizeDoc([...before, ...middle, ...after]);
}

export function insertSilenceAt(nodes: DocNode[], offset: number, tag: SilenceKind): DocNode[] {
  const { left, right } = splitDocAt(nodes, offset);
  return normalizeDoc([
    ...left,
    { id: nextId("silence"), kind: "silence", tag },
    ...right,
  ]);
}

/**
 * Replace [start, end) with plain text (typing a newline, paste, drop,
 * dictation). The new text joins the mark of the text just before it, the way
 * typing inside a marked span would.
 */
export function replaceRange(nodes: DocNode[], start: number, end: number, text: string): DocNode[] {
  const from = Math.max(0, Math.min(start, end));
  const to = Math.max(0, Math.max(start, end));
  const before = splitDocAt(nodes, from).left;
  const after = splitDocAt(nodes, to).right;
  const last = before[before.length - 1];
  const marks = last?.kind === "text" && last.text ? last.marks : undefined;
  return normalizeDoc([
    ...before,
    { id: nextId("text"), kind: "text", text, marks: cleanMarks(marks) },
    ...after,
  ]);
}

/** Model character just before `offset` ("" at the start, " " for a silence). */
export function charBefore(nodes: DocNode[], offset: number): string {
  if (offset <= 0) return "";
  const { left } = splitDocAt(nodes, offset);
  const last = left[left.length - 1];
  if (!last) return "";
  return last.kind === "silence" ? " " : last.text.slice(-1);
}

export function removeSilence(nodes: DocNode[], id: string): DocNode[] {
  return normalizeDoc(nodes.filter((node) => !(node.kind === "silence" && node.id === id)));
}

/** HTML for contenteditable (silence is a non-editable gap). */
export function docToHtml(nodes: DocNode[]): string {
  const parts: string[] = [];
  for (const node of normalizeDoc(nodes)) {
    if (node.kind === "silence") {
      parts.push(
        `<span class="ks-silence ks-silence-${node.tag}" data-silence="${node.tag}" data-id="${node.id}" contenteditable="false" title="${node.tag}">${SILENCE_GLYPH[node.tag]}</span>`,
      );
      continue;
    }
    const marks = cleanMarks(node.marks);
    const escaped = escapeHtml(node.text).replace(/\n/g, "<br>");
    if (!marks) {
      parts.push(escaped);
      continue;
    }
    const classes = ["ks-mark"];
    if (marks.delivery) classes.push(`ks-mark-delivery-${marks.delivery}`);
    if (marks.shape) classes.push(`ks-mark-shape-${marks.shape}`);
    const attrs = [
      `class="${classes.join(" ")}"`,
      marks.delivery ? `data-delivery="${marks.delivery}"` : "",
      marks.shape ? `data-shape="${marks.shape}"` : "",
      `data-id="${node.id}"`,
    ]
      .filter(Boolean)
      .join(" ");
    parts.push(`<span ${attrs}>${escaped}</span>`);
  }
  // A trailing <br> alone does not render an empty last line, so the caret
  // could not move onto it. Add a sentinel <br> that the model ignores.
  const normalized = normalizeDoc(nodes);
  const last = normalized[normalized.length - 1];
  if (last?.kind === "text" && last.text.endsWith("\n")) {
    parts.push('<br data-sentinel="1">');
  }
  return parts.join("") || "<br>";
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const BLOCK_TAGS = new Set(["DIV", "P", "LI", "H1", "H2", "H3", "H4", "H5", "H6", "BLOCKQUOTE", "PRE"]);

function lastChildIsBlock(root: HTMLElement): boolean {
  const last = root.lastChild;
  return last?.nodeType === Node.ELEMENT_NODE && BLOCK_TAGS.has((last as HTMLElement).tagName);
}

/** Read contenteditable DOM back into a document. */
export function htmlToDoc(root: HTMLElement): DocNode[] {
  const nodes: DocNode[] = [];

  const walk = (node: Node, inherited?: MarkAttrs) => {
    if (node.nodeType === Node.TEXT_NODE) {
      const text = node.textContent ?? "";
      if (text) nodes.push({ id: nextId("text"), kind: "text", text, marks: cleanMarks(inherited) });
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    if (el.dataset.silence && SILENCE_SET.has(el.dataset.silence)) {
      nodes.push({
        id: el.dataset.id || nextId("silence"),
        kind: "silence",
        tag: el.dataset.silence as SilenceKind,
      });
      return;
    }
    if (el.tagName === "BR") {
      if (el.dataset.sentinel) return;
      nodes.push({ id: nextId("text"), kind: "text", text: "\n", marks: cleanMarks(inherited) });
      return;
    }
    let marks = inherited;
    if (el.classList.contains("ks-mark") || el.dataset.delivery || el.dataset.shape) {
      marks = cleanMarks({
        delivery: (el.dataset.delivery as Delivery | undefined) ?? inherited?.delivery,
        shape: (el.dataset.shape as LineShape | undefined) ?? inherited?.shape,
      });
    }
    // Browsers wrap new lines in <div>/<p> (Enter, pasted HTML, some IMEs).
    // Treat each block as its own line so line breaks are never lost.
    const block = BLOCK_TAGS.has(el.tagName);
    if (block) breakLine(marks);
    for (const child of Array.from(el.childNodes)) {
      walk(child, marks);
    }
    if (block) breakLine(marks);
  };

  const breakLine = (marks?: MarkAttrs) => {
    const last = nodes[nodes.length - 1];
    if (!last || (last.kind === "text" && last.text.endsWith("\n"))) return;
    nodes.push({ id: nextId("text"), kind: "text", text: "\n", marks: cleanMarks(marks) });
  };

  for (const child of Array.from(root.childNodes)) {
    walk(child);
  }
  // Drop a trailing break added only by closing the last block.
  const tail = nodes[nodes.length - 1];
  if (tail?.kind === "text" && tail.text === "\n" && lastChildIsBlock(root)) nodes.pop();
  return normalizeDoc(nodes);
}

export function makeSilenceBeat(tag: SilenceKind): TimelineBeat {
  return {
    id: nextId("silence"),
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
    id: nextId("speak"),
    kind: "speak",
    text: "",
    delivery: payload.type === "delivery" ? payload.tag : "normal",
    shape: payload.type === "shape" ? payload.tag : "plain",
  });
  return next;
}

// --- legacy chip helpers (migrate / tests) ---

export function parseTokens(text: string): ScriptToken[] {
  const doc = parseDoc(text);
  const tokens: ScriptToken[] = [];
  for (const node of doc) {
    if (node.kind === "silence") {
      tokens.push({ id: node.id, kind: "cue", cueType: "silence", tag: node.tag });
      continue;
    }
    if (node.marks?.delivery) {
      tokens.push({ id: nextId("cue"), kind: "cue", cueType: "delivery", tag: node.marks.delivery });
    }
    if (node.marks?.shape) {
      tokens.push({ id: nextId("cue"), kind: "cue", cueType: "shape", tag: node.marks.shape });
    }
    tokens.push({ id: node.id, kind: "text", text: node.text });
  }
  return tokens.length ? tokens : [{ id: nextId("text"), kind: "text", text: "" }];
}

export function serializeTokens(tokens: ScriptToken[]): string {
  const nodes: DocNode[] = [];
  let pending: MarkAttrs = {};
  for (const token of tokens) {
    if (token.kind === "cue") {
      if (token.cueType === "silence") {
        nodes.push({ id: token.id, kind: "silence", tag: token.tag as SilenceKind });
        pending = {};
      } else if (token.cueType === "delivery") {
        pending = { ...pending, delivery: token.tag as Delivery };
      } else {
        pending = { ...pending, shape: token.tag as LineShape };
      }
      continue;
    }
    nodes.push({
      id: token.id,
      kind: "text",
      text: token.text,
      marks: cleanMarks(pending),
    });
  }
  return serializeDoc(nodes);
}

export function ensureEditableTokens(tokens: ScriptToken[]): ScriptToken[] {
  return tokens.length ? tokens : [{ id: nextId("text"), kind: "text", text: "" }];
}

export function insertCueIntoTokens(
  tokens: ScriptToken[],
  index: number,
  payload: CuePayload,
): ScriptToken[] {
  const next = [...tokens];
  next.splice(index, 0, {
    id: nextId("cue"),
    kind: "cue",
    cueType: payload.type,
    tag: payload.tag,
  });
  return next;
}

export function removeToken(tokens: ScriptToken[], id: string): ScriptToken[] {
  const next = tokens.filter((token) => token.id !== id);
  return next.length ? next : [{ id: nextId("text"), kind: "text", text: "" }];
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
    { id: nextId("cue"), kind: "cue", cueType: payload.type, tag: payload.tag },
    { id: nextId("text"), kind: "text", text: right },
  );
  return next;
}
