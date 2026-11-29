export type Delivery =
  | "normal"
  | "excited"
  | "calm"
  | "firm"
  | "warm"
  | "quiet"
  | "urgent";

export type LineShape = "plain" | "question" | "stress" | "aside";

export type SilenceKind = "beat" | "pause" | "breath" | "long";

export type TimelineBeat =
  | {
      id: string;
      kind: "speak";
      text: string;
      delivery: Delivery;
      shape: LineShape;
    }
  | {
      id: string;
      kind: "silence";
      silence: SilenceKind;
      millis: number;
    };

const SILENCE: Record<string, { kind: SilenceKind; millis: number }> = {
  beat: { kind: "beat", millis: 250 },
  pause: { kind: "pause", millis: 400 },
  short: { kind: "pause", millis: 400 },
  short_pause: { kind: "pause", millis: 400 },
  breath: { kind: "breath", millis: 550 },
  long: { kind: "long", millis: 900 },
  long_pause: { kind: "long", millis: 900 },
};

const DELIVERY = new Set<Delivery>([
  "normal",
  "excited",
  "calm",
  "firm",
  "warm",
  "quiet",
  "urgent",
]);

const SHAPE = new Set<LineShape>(["plain", "question", "stress", "aside"]);

let idCounter = 0;
function nextId(prefix: string): string {
  idCounter += 1;
  return `${prefix}-${idCounter}`;
}

export function parseTimeline(text: string): TimelineBeat[] {
  idCounter = 0;
  const beats: TimelineBeat[] = [];
  let buf = "";
  let delivery: Delivery = "normal";
  let shape: LineShape = "plain";
  const re = /\[([a-zA-Z_]+)\]/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text))) {
    buf += text.slice(last, match.index);
    const tag = match[1].toLowerCase();
    last = match.index + match[0].length;
    const silence = SILENCE[tag];
    if (silence) {
      flushSpeak(beats, buf, delivery, shape);
      buf = "";
      beats.push({
        id: nextId("silence"),
        kind: "silence",
        silence: silence.kind,
        millis: silence.millis,
      });
      continue;
    }
    if (DELIVERY.has(tag as Delivery)) {
      flushSpeak(beats, buf, delivery, shape);
      buf = "";
      delivery = tag as Delivery;
      continue;
    }
    if (SHAPE.has(tag as LineShape)) {
      flushSpeak(beats, buf, delivery, shape);
      buf = "";
      shape = tag as LineShape;
      continue;
    }
    buf += match[0];
  }
  buf += text.slice(last);
  flushSpeak(beats, buf, delivery, shape);
  return beats;
}

function flushSpeak(
  beats: TimelineBeat[],
  buf: string,
  delivery: Delivery,
  shape: LineShape,
) {
  const text = buf.trim();
  if (!text) return;
  beats.push({
    id: nextId("speak"),
    kind: "speak",
    text,
    delivery,
    shape,
  });
}

export function serializeTimeline(beats: TimelineBeat[]): string {
  const parts: string[] = [];
  let delivery: Delivery = "normal";
  let shape: LineShape = "plain";
  for (const beat of beats) {
    if (beat.kind === "silence") {
      parts.push(`[${beat.silence}]`);
      continue;
    }
    if (beat.delivery !== delivery) {
      parts.push(`[${beat.delivery}]`);
      delivery = beat.delivery;
    }
    if (beat.shape !== shape) {
      parts.push(`[${beat.shape}]`);
      shape = beat.shape;
    }
    parts.push(beat.text.trim());
  }
  return parts.join(" ").replace(/\s+/g, " ").trim();
}
