import { convertFileSrc } from "@tauri-apps/api/core";
import { Plus, Trash2 } from "lucide-react";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { VoiceProfile } from "../types/ipc";
import { StyleTakesPanel } from "./StyleTakesPanel";

const SCRIPT_LABEL: Record<VoiceProfile["scriptLanguage"], string> = {
  ta: "voice.tamil",
  hi: "voice.hindi",
  kn: "voice.kannada",
  ml: "voice.malayalam",
  te: "voice.telugu",
};

export function VoiceProfileSidebar() {
  const settings = useAppStore((state) => state.settings);
  const voices = useAppStore((state) => state.voices);
  const selectedVoiceId = useAppStore((state) => state.selectedVoiceId);
  const setSelectedVoiceId = useAppStore((state) => state.setSelectedVoiceId);
  const setAddVoiceOpen = useAppStore((state) => state.setAddVoiceOpen);
  const removeVoice = useAppStore((state) => state.removeVoice);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  return (
    <aside className="flex w-[300px] shrink-0 flex-col border-r border-white/[0.06] bg-surface">
      <div className="border-b border-white/[0.06] px-5 py-5">
        <h1 className="text-lg font-semibold tracking-tight">{t("voice.title")}</h1>
      </div>
      <div className="flex-1 overflow-y-auto px-3 py-3">
        {voices.length === 0 ? <p className="px-2 py-6 text-sm text-muted">{t("voice.empty")}</p> : null}
        <ul className="space-y-2">
          {voices.map((voice) => {
            const selected = voice.id === selectedVoiceId;
            return (
              <li key={voice.id}>
                <button
                  type="button"
                  onClick={() => setSelectedVoiceId(voice.id)}
                  className={`w-full rounded-card border px-3 py-3 text-left transition ${
                    selected
                      ? "border-gold/50 bg-gold/10 shadow-glow"
                      : "border-white/[0.06] bg-panel hover:border-white/12"
                  }`}
                >
                  <span className="block text-sm font-medium">{voice.name}</span>
                  <span className="mt-1.5 block text-xs text-muted">
                    {t(SCRIPT_LABEL[voice.scriptLanguage])} · {voice.durationSec.toFixed(1)}s
                  </span>
                </button>
                <div className="mt-1.5 flex justify-end gap-3 px-1">
                  <button
                    type="button"
                    className="text-xs text-muted transition hover:text-gold"
                    onClick={() => {
                      if (!isTauri()) return;
                      const audio = new Audio(convertFileSrc(voice.audioPath));
                      void audio.play();
                    }}
                  >
                    {t("voice.preview")}
                  </button>
                  <button
                    type="button"
                    className="text-muted transition hover:text-danger"
                    aria-label={t("voice.delete")}
                    onClick={() => {
                      void removeVoice(voice.id).catch((error: unknown) =>
                        setNotice(toAppError(error).message),
                      );
                    }}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
                {selected ? <StyleTakesPanel voice={voice} /> : null}
              </li>
            );
          })}
        </ul>
      </div>
      <div className="border-t border-white/[0.06] p-4">
        <button type="button" onClick={() => setAddVoiceOpen(true)} className="ks-btn-primary flex w-full items-center justify-center gap-2">
          <Plus size={16} />
          {t("voice.add")}
        </button>
      </div>
    </aside>
  );
}
