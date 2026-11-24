import { convertFileSrc } from "@tauri-apps/api/core";
import { Plus, Trash2 } from "lucide-react";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { VoiceProfile } from "../types/ipc";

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
    <aside className="flex w-[300px] shrink-0 flex-col border-r border-white/10 bg-[#15160f]">
      <div className="border-b border-white/10 px-5 py-5">
        <p className="text-[11px] uppercase tracking-[0.28em] text-gold">{t("appName")}</p>
        <h1 className="mt-2 text-lg font-medium">{t("voice.title")}</h1>
      </div>
      <div className="flex-1 overflow-y-auto px-3 py-3">
        {voices.length === 0 ? <p className="px-2 py-6 text-sm text-parchment/50">{t("voice.empty")}</p> : null}
        <ul className="space-y-2">
          {voices.map((voice) => {
            const selected = voice.id === selectedVoiceId;
            return (
              <li key={voice.id}>
                <button
                  type="button"
                  onClick={() => setSelectedVoiceId(voice.id)}
                  className={`w-full border px-3 py-3 text-left ${selected ? "border-gold/70 bg-gold/10" : "border-white/10"}`}
                >
                  <span className="block text-sm">{voice.name}</span>
                  <span className="mt-1 block text-xs text-parchment/50">
                    {t(SCRIPT_LABEL[voice.scriptLanguage])} · {voice.durationSec.toFixed(1)}s
                  </span>
                </button>
                <div className="mt-1 flex justify-end gap-2 px-1">
                  <button
                    type="button"
                    className="text-xs text-parchment/60"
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
                    className="text-parchment/60"
                    aria-label={t("voice.delete")}
                    onClick={() => {
                      void removeVoice(voice.id).catch((error: unknown) => setNotice(toAppError(error).message));
                    }}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      </div>
      <div className="border-t border-white/10 p-4">
        <button
          type="button"
          onClick={() => setAddVoiceOpen(true)}
          className="flex w-full items-center justify-center gap-2 border border-gold/50 py-3 text-sm text-gold"
        >
          <Plus size={16} />
          {t("voice.add")}
        </button>
      </div>
    </aside>
  );
}
