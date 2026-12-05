import { useEffect, useRef, useState } from "react";
import { Loader2, Mic, Square } from "lucide-react";
import { isTauri, toAppError, transcribeDictation } from "../api/tauri";
import { translate } from "../i18n";
import { MAX_RECORDING_MS, MicError, startRecording, type Recorder } from "../lib/recorder";
import { detectScriptLanguage } from "../lib/scriptLanguage";
import { useAppStore } from "../store/useAppStore";
import { plainTextFromDoc, parseDoc } from "../harness/cues";

type Phase = "idle" | "recording" | "transcribing";

const LANGUAGE_KEYS: Record<string, string> = {
  ta: "voice.tamil",
  hi: "voice.hindi",
  kn: "voice.kannada",
  ml: "voice.malayalam",
  te: "voice.telugu",
};

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);
const SHORTCUT_LABEL = isMac ? "⌘⇧D" : "Ctrl+Shift+D";

/**
 * Offline dictation into the script editor: click (or ⌘/Ctrl+Shift+D) to
 * start, again to stop. Audio is transcribed by Whisper in the local engine
 * in the language of the script being written (else the selected voice's)
 * and inserted at the caret.
 */
export function DictationButton() {
  const settings = useAppStore((state) => state.settings);
  const dictation = useAppStore((state) => state.dictation);
  const voices = useAppStore((state) => state.voices);
  const selectedVoiceId = useAppStore((state) => state.selectedVoiceId);
  const draft = useAppStore((state) => state.draft);
  const busy = useAppStore((state) => state.busy);
  const insertText = useAppStore((state) => state.insertText);
  const setNotice = useAppStore((state) => state.setNotice);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const uiLanguage = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(uiLanguage, path, vars);

  const [phase, setPhase] = useState<Phase>("idle");
  const [level, setLevel] = useState(0);
  const recorder = useRef<Recorder | null>(null);
  const meter = useRef<number | null>(null);
  const limit = useRef<number | null>(null);

  const voice = voices.find((item) => item.id === selectedVoiceId);
  // Dictate in the script already on the page; else the voice's; else the UI language if Indic.
  const language =
    detectScriptLanguage(plainTextFromDoc(parseDoc(draft))) ??
    voice?.scriptLanguage ??
    (uiLanguage in LANGUAGE_KEYS ? uiLanguage : "ta");
  const languageName = t(LANGUAGE_KEYS[language] ?? "voice.tamil");
  const ready = dictation?.state === "ready";

  const clearTimers = () => {
    if (meter.current != null) window.clearInterval(meter.current);
    if (limit.current != null) window.clearTimeout(limit.current);
    meter.current = null;
    limit.current = null;
    setLevel(0);
  };

  const begin = async () => {
    if (!ready) {
      setNotice(t("dictation.needModel"));
      setModelSetupOpen(true);
      return;
    }
    if (busy === "speech") {
      setNotice(t("dictation.busy"));
      return;
    }
    try {
      recorder.current = await startRecording();
    } catch (error) {
      const kind = error instanceof MicError ? error.kind : "denied";
      setNotice(t(`dictation.${kind}`));
      return;
    }
    setPhase("recording");
    meter.current = window.setInterval(() => setLevel(recorder.current?.level() ?? 0), 80);
    limit.current = window.setTimeout(() => void finish(), MAX_RECORDING_MS);
  };

  const finish = async () => {
    const active = recorder.current;
    recorder.current = null;
    clearTimers();
    if (!active) return;
    setPhase("transcribing");
    try {
      const wav = await active.stop();
      if (!wav) {
        setNotice(t("dictation.nothingHeard"));
        return;
      }
      const text = await transcribeDictation(wav, language);
      if (text.trim()) insertText(text);
      else setNotice(t("dictation.nothingHeard"));
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setPhase("idle");
    }
  };

  const toggle = () => {
    if (phase === "recording") void finish();
    else if (phase === "idle") void begin();
  };

  // ⌘/Ctrl+Shift+D toggles dictation; Escape cancels a recording.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === "d") {
        event.preventDefault();
        toggle();
      } else if (event.key === "Escape" && recorder.current) {
        recorder.current.cancel();
        recorder.current = null;
        clearTimers();
        setPhase("idle");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Release the microphone if the editor unmounts mid-recording.
  useEffect(
    () => () => {
      recorder.current?.cancel();
      clearTimers();
    },
    [],
  );

  if (!isTauri()) return null;

  const recording = phase === "recording";
  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        onClick={toggle}
        disabled={phase === "transcribing"}
        aria-pressed={recording}
        title={`${t("dictation.start")} · ${languageName} · ${t("dictation.hint", { key: SHORTCUT_LABEL })}`}
        className={`ks-btn-ghost inline-flex items-center gap-2 ${recording ? "!border-danger/50 !text-danger" : ""}`}
      >
        {phase === "transcribing" ? (
          <Loader2 size={16} className="animate-spin" />
        ) : recording ? (
          <Square size={14} />
        ) : (
          <Mic size={16} />
        )}
        {recording ? t("dictation.stop") : t("dictation.start")}
        {!recording && phase === "idle" ? <span className="text-xs text-muted">{languageName}</span> : null}
      </button>
      {recording ? (
        <span className="flex items-center gap-2 text-xs text-muted" aria-live="polite">
          <span className="relative h-1.5 w-16 overflow-hidden rounded-full bg-white/10">
            <span
              className="absolute inset-y-0 left-0 rounded-full bg-danger transition-[width] duration-75"
              style={{ width: `${Math.round(level * 100)}%` }}
            />
          </span>
          {t("dictation.listening", { language: languageName })}
        </span>
      ) : null}
      {phase === "transcribing" ? (
        <span className="text-xs text-muted" aria-live="polite">
          {t("dictation.transcribing")}
        </span>
      ) : null}
    </div>
  );
}
