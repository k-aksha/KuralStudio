import { Download, History, Settings } from "lucide-react";
import mark from "../assets/kural-mark-transparent.png";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function TopBar() {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const historyOpen = useAppStore((state) => state.historyOpen);
  const setHistoryOpen = useAppStore((state) => state.setHistoryOpen);
  const setSettingsOpen = useAppStore((state) => state.setSettingsOpen);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);
  const provider = settings?.ttsProvider ?? "local";
  const engineName =
    provider === "openai"
      ? `OpenAI · ${settings?.openaiVoice ?? "nova"}`
      : provider === "gemini"
        ? `Gemini · ${settings?.geminiVoice ?? "Kore"}`
        : provider === "ollama"
          ? `Ollama · ${settings?.ollamaModel ?? "phonon"}`
          : model?.modelName || "IndicF5";

  return (
    <header className="relative z-10 flex h-14 shrink-0 items-center justify-between border-b border-white/[0.06] bg-surface/90 px-5 backdrop-blur-md">
      <div className="flex items-center gap-3">
        <img
          src={mark}
          alt=""
          className="h-8 w-8 object-contain"
          draggable={false}
        />
        <p className="text-base font-semibold tracking-tight text-parchment">{t("appName")}</p>
      </div>
      <div className="flex items-center gap-2">
        <span className="ks-pill-muted max-w-[220px] truncate" title={engineName}>
          {engineName}
        </span>
        <button
          type="button"
          aria-label={t("setup.downloadsButton")}
          title={t("setup.downloadsButton")}
          onClick={() => setModelSetupOpen(true)}
          className="ks-icon-btn"
        >
          <Download size={16} />
        </button>
        <button
          type="button"
          aria-label={t("settings.title")}
          onClick={() => setSettingsOpen(true)}
          className="ks-icon-btn"
        >
          <Settings size={16} />
        </button>
        <button
          type="button"
          aria-label={t("history.title")}
          onClick={() => setHistoryOpen(!historyOpen)}
          className="ks-icon-btn"
        >
          <History size={16} />
        </button>
      </div>
    </header>
  );
}
