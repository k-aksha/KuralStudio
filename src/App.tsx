import { useEffect, useState } from "react";
import {
  isTauri,
  onDictationDownloadProgress,
  onDownloadProgress,
  onEngineStatus,
  onGenerationProgress,
} from "./api/tauri";
import { AddVoiceModal } from "./components/AddVoiceModal";
import { AudioPlayer } from "./components/AudioPlayer";
import { BootSplash } from "./components/BootSplash";
import { ComparePanel } from "./components/ComparePanel";
import { ConsentModal } from "./components/ConsentModal";
import { CuePalette } from "./components/CuePalette";
import { HistoryDrawer } from "./components/HistoryDrawer";
import { isSetupDone, ModelSetupPanel } from "./components/ModelSetupPanel";
import { SettingsPage } from "./components/SettingsPage";
import { TamilEditor } from "./components/TamilEditor";
import { TopBar } from "./components/TopBar";
import { VoiceProfileSidebar } from "./components/VoiceProfileSidebar";
import { useAppStore } from "./store/useAppStore";

export default function App() {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const preview = useAppStore((state) => state.preview);
  const notice = useAppStore((state) => state.notice);
  const noticeKind = useAppStore((state) => state.noticeKind);
  const modelSetupOpen = useAppStore((state) => state.modelSetupOpen);
  const settingsOpen = useAppStore((state) => state.settingsOpen);
  const bootstrap = useAppStore((state) => state.bootstrap);
  const setDownload = useAppStore((state) => state.setDownload);
  const setGeneration = useAppStore((state) => state.setGeneration);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setNotice = useAppStore((state) => state.setNotice);
  const setDictationDownload = useAppStore((state) => state.setDictationDownload);
  const refreshDictation = useAppStore((state) => state.refreshDictation);
  const [setupDone, setSetupDone] = useState(isSetupDone);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    document.documentElement.lang = settings?.uiLanguage ?? "en";
  }, [settings?.uiLanguage]);

  useEffect(() => {
    if (!isTauri()) return;
    const stops: Array<() => void> = [];
    void onDownloadProgress((event) => setDownload(event)).then((stop) => stops.push(stop));
    void onDictationDownloadProgress((event) => setDictationDownload(event)).then((stop) =>
      stops.push(stop),
    );
    void onGenerationProgress((event) => setGeneration(event)).then((stop) => stops.push(stop));
    void onEngineStatus(() => undefined).then((stop) => stops.push(stop));
    return () => {
      for (const stop of stops) stop();
    };
  }, [setDownload, setGeneration, setDictationDownload]);

  const consented = settings?.consentAccepted === true;
  const modelReady = model?.state === "ready";
  const cloudReady = Boolean(settings?.ttsProvider && settings.ttsProvider !== "local");
  const engineReady = modelReady || cloudReady;
  const showStudio = consented && (preview || engineReady) && !settingsOpen;
  // First run: the setup guide stays up until the user finishes it, even after
  // the voice engine is in, so dictation and "enable a voice" are not missed.
  const showSetup = consented && !preview && (!engineReady || !setupDone) && !settingsOpen;

  return (
    <main className="relative flex h-full flex-col overflow-hidden bg-ink text-parchment">
      <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_top_right,rgba(255,107,0,0.08),transparent_42%),radial-gradient(ellipse_at_bottom_left,rgba(255,255,255,0.03),transparent_40%)]" />
      {notice ? (
        <button
          type="button"
          onClick={() => setNotice(null)}
          className={`relative z-[80] shrink-0 border-b px-5 py-3 text-left text-sm leading-relaxed ${
            noticeKind === "ok"
              ? "border-success/20 bg-success/15 text-success"
              : "border-danger/25 bg-danger/15 text-[#ffb4b4]"
          }`}
        >
          {notice}
        </button>
      ) : null}
      {!settings ? <BootSplash /> : null}
      {showStudio ? (
        <>
          <TopBar />
          <div className="relative flex min-h-0 flex-1">
            <VoiceProfileSidebar />
            <section className="flex min-w-0 flex-1 flex-col">
              <TamilEditor />
              <ComparePanel />
              <AudioPlayer />
            </section>
            <CuePalette />
            <HistoryDrawer />
          </div>
        </>
      ) : null}
      {!consented && settings ? <ConsentModal /> : null}
      {showSetup || modelSetupOpen ? (
        <ModelSetupPanel
          blocking
          onClose={() => {
            setSetupDone(isSetupDone());
            setModelSetupOpen(false);
            void refreshDictation();
          }}
        />
      ) : null}
      <AddVoiceModal />
      {consented ? <SettingsPage /> : null}
    </main>
  );
}
