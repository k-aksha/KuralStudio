/**
 * Microphone capture for dictation.
 *
 * Records raw PCM through Web Audio and encodes a 16 kHz mono 16-bit WAV here,
 * so the result is identical in WebView2 (Windows) and WKWebView (macOS),
 * whose MediaRecorder formats differ (webm/opus vs mp4/aac) and which the
 * engine could not all decode.
 */

const TARGET_RATE = 16000;
/** Hard stop so a forgotten mic does not record forever. */
export const MAX_RECORDING_MS = 120_000;

export type Recorder = {
  /** Stop and return the WAV as base64 (empty string if nothing was heard). */
  stop: () => Promise<string>;
  /** Stop and throw the audio away. */
  cancel: () => void;
  /** Current input level, 0..1, for a meter. */
  level: () => number;
};

export class MicError extends Error {
  constructor(public readonly kind: "denied" | "missing" | "unsupported") {
    super(kind);
  }
}

export async function startRecording(): Promise<Recorder> {
  if (!navigator.mediaDevices?.getUserMedia) throw new MicError("unsupported");
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
  } catch (error) {
    const name = (error as DOMException)?.name;
    if (name === "NotFoundError" || name === "OverconstrainedError") throw new MicError("missing");
    throw new MicError("denied");
  }

  const AudioCtx: typeof AudioContext =
    window.AudioContext ?? (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
  const context = new AudioCtx();
  const source = context.createMediaStreamSource(stream);
  // ScriptProcessor is deprecated but is the one capture path that works the
  // same in both webviews without shipping a separate worklet file.
  const processor = context.createScriptProcessor(4096, 1, 1);
  const chunks: Float32Array[] = [];
  let currentLevel = 0;

  processor.onaudioprocess = (event) => {
    const input = event.inputBuffer.getChannelData(0);
    chunks.push(new Float32Array(input));
    let sum = 0;
    for (let i = 0; i < input.length; i += 1) sum += input[i]! * input[i]!;
    currentLevel = Math.min(1, Math.sqrt(sum / input.length) * 4);
  };
  source.connect(processor);
  processor.connect(context.destination);

  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    processor.onaudioprocess = null;
    processor.disconnect();
    source.disconnect();
    for (const track of stream.getTracks()) track.stop();
    void context.close();
  };

  return {
    level: () => currentLevel,
    cancel: close,
    stop: async () => {
      const rate = context.sampleRate;
      close();
      const samples = concat(chunks);
      if (samples.length < rate / 4) return "";
      return toBase64(encodeWav(downsample(samples, rate, TARGET_RATE), TARGET_RATE));
    },
  };
}

function concat(chunks: Float32Array[]): Float32Array {
  const total = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
  const out = new Float32Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.length;
  }
  return out;
}

/** Box-filter downsample: averages each output step, which also low-passes. */
function downsample(input: Float32Array, from: number, to: number): Float32Array {
  if (from === to) return input;
  const ratio = from / to;
  const length = Math.floor(input.length / ratio);
  const out = new Float32Array(length);
  for (let i = 0; i < length; i += 1) {
    const start = Math.floor(i * ratio);
    const end = Math.min(input.length, Math.floor((i + 1) * ratio));
    let sum = 0;
    for (let j = start; j < end; j += 1) sum += input[j]!;
    out[i] = end > start ? sum / (end - start) : 0;
  }
  return out;
}

function encodeWav(samples: Float32Array, rate: number): Uint8Array {
  const buffer = new ArrayBuffer(44 + samples.length * 2);
  const view = new DataView(buffer);
  const write = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i += 1) view.setUint8(offset + i, text.charCodeAt(i));
  };
  write(0, "RIFF");
  view.setUint32(4, 36 + samples.length * 2, true);
  write(8, "WAVE");
  write(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  write(36, "data");
  view.setUint32(40, samples.length * 2, true);
  for (let i = 0; i < samples.length; i += 1) {
    const clamped = Math.max(-1, Math.min(1, samples[i]!));
    view.setInt16(44 + i * 2, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
  }
  return new Uint8Array(buffer);
}

function toBase64(bytes: Uint8Array): string {
  let binary = "";
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    binary += String.fromCharCode(...bytes.subarray(i, i + step));
  }
  return btoa(binary);
}
