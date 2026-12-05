import { useRef } from "react";
import { Upload } from "lucide-react";
import { isTauri, toAppError } from "../api/tauri";
import { plainTextFromDoc, parseDoc } from "../harness/cues";
import { estimateChunks, translate } from "../i18n";
import { pickAndReadScriptFile } from "../lib/importScript";
import { detectScriptLanguage } from "../lib/scriptLanguage";
import { useAppStore } from "../store/useAppStore";
import { DictationButton } from "./DictationButton";
import { ScriptLinearEditor } from "./ScriptLinearEditor";

function estimateHarnessChunks(text: string): number {
  const stripped = plainTextFromDoc(parseDoc(text)).replace(/\s+/g, " ").trim();
  if (!stripped) return 0;
  return estimateChunks(stripped);
}

export function TamilEditor() {
  const settings = useAppStore((state) => state.settings);
  const draft = useAppStore((state) => state.draft);
  const setDraft = useAppStore((state) => state.setDraft);
  const speak = useAppStore((state) => state.speak);
  const stopSpeech = useAppStore((state) => state.stopSpeech);
  const busy = useAppStore((state) => state.busy);
  const selectedVoiceId = useAppStore((state) => state.selectedVoiceId);
  const voices = useAppStore((state) => state.voices);
  const generation = useAppStore((state) => state.generation);
  const setNotice = useAppStore((state) => state.setNotice);
  const uploading = useRef(false);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const speaking = busy === "speech";
  const plainDraft = plainTextFromDoc(parseDoc(draft));
  const chunks = estimateHarnessChunks(draft);
  const characters = [...plainDraft].length;
  const selectedVoice = voices.find((voice) => voice.id === selectedVoiceId);
  // The label names the script being written; the voice's language is only the fallback.
  const scriptLanguage = detectScriptLanguage(plainDraft) ?? selectedVoice?.scriptLanguage;
  const scriptLabel = scriptLanguage
    ? t(
        `voice.${
          { ta: "tamil", hi: "hindi", kn: "kannada", ml: "malayalam", te: "telugu" }[scriptLanguage] ?? "tamil"
        }`,
      )
    : null;
  const canGenerate = Boolean(selectedVoiceId) && plainDraft.trim().length > 0;

  async function onUpload() {
    if (!isTauri() || uploading.current) return;
    uploading.current = true;
    try {
      const text = await pickAndReadScriptFile();
      if (text == null) return;
      if (!text.trim()) {
        setNotice(t("editor.uploadEmpty"));
        return;
      }
      setDraft(text.trim());
      setNotice(t("editor.uploadOk"), "ok");
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      uploading.current = false;
    }
  }

  return (
    <section className="flex min-h-0 flex-1 flex-col px-8 py-6">
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <span className="ks-pill-muted">{t("editor.characters", { count: characters })}</span>
        {scriptLabel ? <span className="ks-pill-muted">{scriptLabel}</span> : null}
        <span className="ks-pill-muted">{t("editor.chunks", { count: chunks })}</span>
      </div>

      <ScriptLinearEditor value={draft} onChange={setDraft} />

      <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" onClick={() => void onUpload()} className="ks-btn-ghost inline-flex items-center gap-2">
            <Upload size={16} />
            {t("editor.upload")}
          </button>
          <DictationButton />
        </div>

        <div className="flex flex-wrap items-center gap-3">
          {!selectedVoiceId && !speaking ? (
            <span className="text-xs text-muted">{t("editor.noVoiceHint")}</span>
          ) : null}
          {speaking && generation ? (
            <div className="min-w-[140px]">
              <div className="ks-progress">
                <div className="ks-progress-fill" style={{ width: `${generation.percent}%` }} />
              </div>
              <p className="mt-1 text-xs text-muted">
                {generation.currentChunk}/{generation.totalChunks}
              </p>
            </div>
          ) : null}
          <button
            type="button"
            disabled={!draft.trim()}
            onClick={() => setDraft("")}
            className="ks-btn-ghost"
          >
            {t("editor.clear")}
          </button>
          {speaking ? (
            <button type="button" onClick={() => void stopSpeech()} className="ks-btn-ghost">
              {t("editor.cancel")}
            </button>
          ) : (
            <button
              type="button"
              disabled={!canGenerate}
              onClick={() => void speak()}
              className="ks-btn-primary"
            >
              {t("editor.generate")}
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
