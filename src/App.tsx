import { useEffect } from "react";
import { History, Settings } from "lucide-react";
import { isTauri, onDownloadProgress, onEngineStatus, onGenerationProgress } from "./api/tauri";
import { translate } from "./i18n";
import { AddVoiceModal } from "./components/AddVoiceModal";
import { AudioPlayer } from "./components/AudioPlayer";
import { ConsentModal } from "./components/ConsentModal";
import { HistoryDrawer } from "./components/HistoryDrawer";
import { ModelSetupPanel } from "./components/ModelSetupPanel";
import { SettingsModal } from "./components/SettingsModal";
import { TamilEditor } from "./components/TamilEditor";
import { VoiceProfileSidebar } from "./components/VoiceProfileSidebar";
import { useAppStore } from "./store/useAppStore";

export default function App() {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const preview = useAppStore((state) => state.preview);
  const notice = useAppStore((state) => state.notice);
  const noticeKind = useAppStore((state) => state.noticeKind);
  const modelSetupOpen = useAppStore((state) => state.modelSetupOpen);
  const historyOpen = useAppStore((state) => state.historyOpen);
  const bootstrap = useAppStore((state) => state.bootstrap);
  const setDownload = useAppStore((state) => state.setDownload);
  const setGeneration = useAppStore((state) => state.setGeneration);
  const setSettingsOpen = useAppStore((state) => state.setSettingsOpen);
  const setHistoryOpen = useAppStore((state) => state.setHistoryOpen);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    if (!isTauri()) return;
    const stops: Array<() => void> = [];
    void onDownloadProgress((event) => setDownload(event)).then((stop) => stops.push(stop));
    void onGenerationProgress((event) => setGeneration(event)).then((stop) => stops.push(stop));
    void onEngineStatus(() => undefined).then((stop) => stops.push(stop));
    return () => {
      for (const stop of stops) stop();
    };
  }, [setDownload, setGeneration]);

  const consented = settings?.consentAccepted === true;
  const modelReady = model?.state === "ready";
  const showStudio = consented && (preview || modelReady);
  const showSetup = consented && !preview && !modelReady;

  return (
    <main className="relative h-full overflow-hidden bg-ink text-parchment">
      <div className="absolute inset-x-0 top-0 z-10 h-px bg-gold/80" />
      {notice ? (
        <button
          type="button"
          onClick={() => setNotice(null)}
          className={`absolute inset-x-0 top-0 z-50 px-8 py-3 text-left text-sm ${
            noticeKind === "ok"
              ? "bg-[#243024] text-[#d5ecc4]"
              : "bg-[#3a2424] text-[#f0c7c7]"
          }`}
        >
          {notice}
        </button>
      ) : null}
      {showStudio ? (
        <div className="flex h-full">
          <VoiceProfileSidebar />
          <section className="flex min-w-0 flex-1 flex-col">
            <header className="flex items-center justify-between border-b border-white/10 px-8 py-4">
              <p className="text-sm text-parchment/70">{t("tagline")}</p>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  aria-label={t("history.title")}
                  onClick={() => setHistoryOpen(!historyOpen)}
                  className="border border-white/10 p-2"
                >
                  <History size={16} />
                </button>
                <button
                  type="button"
                  aria-label={t("settings.title")}
                  onClick={() => setSettingsOpen(true)}
                  className="border border-white/10 p-2"
                >
                  <Settings size={16} />
                </button>
              </div>
            </header>
            <TamilEditor />
            <AudioPlayer />
          </section>
          <HistoryDrawer />
        </div>
      ) : null}
      {!consented && settings ? <ConsentModal /> : null}
      {showSetup || modelSetupOpen ? (
        <ModelSetupPanel blocking onClose={showSetup ? undefined : () => setModelSetupOpen(false)} />
      ) : null}
      <AddVoiceModal />
      {consented ? <SettingsModal /> : null}
    </main>
  );
}
