// Captures real Kural Studio screens (browser preview of the app, `npm run dev`)
// at 2x for the product-tour film. Each shot sets app state through the stores.
// Usage: node capture.mjs <puppeteer-core dir> [shot ...]
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const puppeteer = (await import(pathToFileURL(join(process.argv[2], "lib/puppeteer/puppeteer-core.js")).href)).default;
const only = process.argv.slice(3);
const out = join(here, "assets", "shots");
mkdirSync(out, { recursive: true });

const APP = "http://localhost:1420/";
const W = 1440;
const H = 900;

const TA = [
  { id: "a", kind: "text", text: "வணக்கம்! " },
  { id: "b", kind: "silence", tag: "beat" },
  { id: "c", kind: "text", text: " இன்று நாம் " },
  { id: "d", kind: "text", text: "ஒரு புதிய கதையைத் தொடங்குவோம்.", marks: { delivery: "warm" } },
  { id: "e", kind: "silence", tag: "pause" },
  { id: "f", kind: "text", text: " நீங்கள் தயாரா?", marks: { shape: "question" } },
];
const TA_MARK1 = [
  { id: "a", kind: "text", text: "வணக்கம்! இன்று நாம் " },
  { id: "d", kind: "text", text: "ஒரு புதிய கதையைத் தொடங்குவோம்.", marks: { delivery: "warm" } },
  { id: "f", kind: "text", text: " நீங்கள் தயாரா?" },
];
const TA_MARK2 = [
  { id: "a", kind: "text", text: "வணக்கம்! " },
  { id: "b", kind: "silence", tag: "beat" },
  { id: "c", kind: "text", text: " இன்று நாம் " },
  { id: "d", kind: "text", text: "ஒரு புதிய கதையைத் தொடங்குவோம்.", marks: { delivery: "warm" } },
  { id: "f", kind: "text", text: " நீங்கள் தயாரா?" },
];
const TA_PLAIN = [{ id: "a", kind: "text", text: "வணக்கம்! இன்று நாம் ஒரு புதிய கதையைத் தொடங்குவோம். நீங்கள் தயாரா?" }];
const HI = [{ id: "a", kind: "text", text: "नमस्ते! आज हम एक नई कहानी शुरू करते हैं।" }];

const voice = (styleRefs = {}) => ({
  id: "v1",
  name: "Ak",
  audioPath: "",
  refText: "வணக்கம், இது என் குரல்.",
  durationSec: 11.4,
  createdAt: "2026-12-01T10:00:00Z",
  scriptLanguage: "ta",
  styleRefs,
});
const TAKES = {
  warm: { audioPath: "", refText: "", durationSec: 8.2 },
  excited: { audioPath: "", refText: "", durationSec: 7.1 },
  calm: { audioPath: "", refText: "", durationSec: 9.4 },
};
const record = (id, seconds) => ({
  id,
  voiceProfileId: "v1",
  inputText: "வணக்கம்! இன்று நாம் ஒரு புதிய கதையைத் தொடங்குவோம்.",
  normalizedText: "",
  audioPath: "",
  durationSec: seconds,
  generationTimeMs: 4200,
  createdAt: "2026-12-01T10:05:00Z",
});

const GB = 1024 ** 3;
const preflight = {
  os: "macos",
  osVersion: "15.2",
  arch: "aarch64",
  ramBytes: 16 * GB,
  freeDiskBytes: 212 * GB,
  neededDiskBytes: 5 * GB,
  checks: [
    { id: "platform", level: "ok", message: "Apple Silicon Mac, macOS 15.2" },
    { id: "memory", level: "ok", message: "16 GB memory" },
    { id: "disk", level: "ok", message: "212 GB free" },
  ],
};

// Each shot: a function run in the page with (stores, cues, data).
const shots = {
  "setup-runtime": {
    app: { preview: false, modelSetupOpen: true, model: { state: "missing", activeModelPath: null, modelName: "IndicF5", installedSizeBytes: 0, hasHfToken: false } },
    setup: { preflight, runtime: { state: "installing", needed: true, runtimeId: "py312", installedBytes: 0, downloadBytes: 1.3 * GB }, runtimeProgress: { stage: "packages", percent: 46, detail: "torch 2.5 · 312 MB of 680 MB" } },
  },
  "setup-model": {
    app: {
      preview: false,
      modelSetupOpen: true,
      model: { state: "downloading", activeModelPath: null, modelName: "IndicF5", installedSizeBytes: 0, hasHfToken: true },
      download: { fileName: "model.safetensors", fileIndex: 2, totalFiles: 4, downloadedBytes: 0.9 * GB, totalBytes: 1.35 * GB, overallPercent: 64, speedBytesPerSec: 18.4 * 1024 ** 2, phase: "downloading" },
    },
    setup: { preflight, runtime: { state: "ready", needed: true, runtimeId: "py312", installedBytes: 1.3 * GB, downloadBytes: 0 }, runtimeProgress: null },
  },
  "setup-done": {
    app: {
      preview: false,
      modelSetupOpen: true,
      model: { state: "ready", activeModelPath: "/m", modelName: "IndicF5", installedSizeBytes: 1.35 * GB, hasHfToken: true },
      dictation: { state: "ready", modelName: "whisper-large-v3-turbo", installedSizeBytes: 1.6 * GB, downloadSizeBytes: 0 },
    },
    setup: { preflight, runtime: { state: "ready", needed: true, runtimeId: "py312", installedBytes: 1.3 * GB, downloadBytes: 0 }, runtimeProgress: null },
  },
  "studio-empty": { app: { voices: [], selectedVoiceId: null, doc: [] } },
  "add-voice": { app: { voices: [], selectedVoiceId: null, doc: [], addVoiceOpen: true } },
  "studio-voice": { app: { voices: [voice()], selectedVoiceId: "v1", doc: [] } },
  "studio-takes": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: [] } },
  "studio-dictate": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: [{ id: "a", kind: "text", text: "வணக்கம்! இன்று நாம்" }] }, dictation: "recording" },
  "studio-typed": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: TA_PLAIN } },
  "studio-mark1": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: TA_MARK1 } },
  "studio-mark2": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: TA_MARK2 } },
  "studio-marked": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: TA } },
  "studio-hindi": { app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: HI } },
  "studio-generating": {
    app: {
      voices: [voice(TAKES)],
      selectedVoiceId: "v1",
      doc: TA,
      busy: "speech",
      generation: { jobId: "j", stage: "synthesizing", currentChunk: 1, totalChunks: 2, percent: 58 },
    },
  },
  "studio-output": {
    app: { voices: [voice(TAKES)], selectedVoiceId: "v1", doc: TA, activeOutput: record("g2", 6.8), history: [record("g2", 6.8), record("g1", 7.2)] },
  },
  "studio-compare": {
    app: {
      voices: [voice(TAKES)],
      selectedVoiceId: "v1",
      doc: TA,
      activeOutput: record("g2", 6.8),
      history: [record("g2", 6.8), record("g1", 7.2)],
      compareA: record("g1", 7.2),
      compareB: record("g2", 6.8),
    },
  },
};

const browser = await puppeteer.launch({
  executablePath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  headless: true,
  defaultViewport: { width: W, height: H, deviceScaleFactor: 2 },
});
const rects = {};
try {
  for (const [name, shot] of Object.entries(shots)) {
    if (only.length && !only.includes(name)) continue;
    const page = await browser.newPage();
    page.on("pageerror", (error) => console.warn(`[${name}] ${error.message}`));
    await page.goto(APP, { waitUntil: "networkidle0" });
    await page.evaluate(async (shot) => {
      const app = (await import("/src/store/useAppStore.ts")).useAppStore;
      const setup = (await import("/src/store/useSetupStore.ts")).useSetupStore;
      const cues = await import("/src/harness/cues.ts");
      await new Promise((resolve) => setTimeout(resolve, 300));
      const base = app.getState().settings;
      app.setState({ settings: { ...base, consentAccepted: true } });
      const { doc, ...rest } = shot.app || {};
      if (doc) rest.draft = cues.serializeDoc(doc);
      app.setState(rest);
      if (shot.setup) setup.setState(shot.setup);
      document.activeElement && document.activeElement.blur && document.activeElement.blur();
      await new Promise((resolve) => setTimeout(resolve, 200));
      // The dictation button only renders inside the desktop shell; add the same markup.
      const upload = [...document.querySelectorAll("button")].find((b) => /Upload text/.test(b.textContent));
      if (upload && shot.app && shot.app.voices && shot.app.voices.length) {
        const rec = shot.dictation === "recording";
        const mic = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/></svg>';
        const sq = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="18" x="3" y="3" rx="2"/></svg>';
        const wrap = document.createElement("div");
        wrap.className = "flex items-center gap-2";
        wrap.innerHTML = rec
          ? `<button type="button" class="ks-btn-ghost inline-flex items-center gap-2 !border-danger/50 !text-danger">${sq}Stop</button><span class="flex items-center gap-2 text-xs text-muted"><span class="relative h-1.5 w-16 overflow-hidden rounded-full bg-white/10"><span class="absolute inset-y-0 left-0 rounded-full bg-danger" style="width:62%"></span></span>Listening in Tamil… click Stop when done</span>`
          : `<button type="button" class="ks-btn-ghost inline-flex items-center gap-2">${mic}Dictate<span class="text-xs text-muted">Tamil</span></button>`;
        upload.after(wrap);
      }
    }, shot);
    await page.evaluate(() => document.fonts.ready);
    await new Promise((resolve) => setTimeout(resolve, 900));
    await page.screenshot({ path: join(out, `${name}.png`) });
    const measured = await page.evaluate((phrases) => {
      const found = {};
      const editor = document.querySelector("[contenteditable]");
      if (!editor) return found;
      const walker = document.createTreeWalker(editor, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        for (const phrase of phrases) {
          const at = node.textContent.indexOf(phrase);
          if (at < 0) continue;
          const range = document.createRange();
          range.setStart(node, at);
          range.setEnd(node, at + phrase.length);
          const r = range.getBoundingClientRect();
          found[phrase] = [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)];
        }
      }
      const r = editor.firstElementChild ? editor.getBoundingClientRect() : null;
      return found;
    }, ["ஒரு புதிய கதையைத் தொடங்குவோம்.", "வணக்கம்!", "நீங்கள் தயாரா?", "இன்று நாம்"]);
    rects[name] = await page.evaluate(() =>
      [...document.querySelectorAll("button, [contenteditable], input, textarea, h2, h3")]
        .map((el) => {
          const r = el.getBoundingClientRect();
          return { tag: el.tagName, text: (el.textContent || el.placeholder || "").trim().slice(0, 40), x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
        })
        .filter((r) => r.w > 0 && r.h > 0 && r.y < 900),
    );
    rects[name].push({ tag: "PHRASES", phrases: measured });
    console.log("captured", name);
    await page.close();
  }
} finally {
  await browser.close();
  if (!only.length) {
    const { writeFileSync } = await import("node:fs");
    writeFileSync(join(here, "rects.json"), JSON.stringify(rects, null, 1));
  }
}
