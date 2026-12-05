import { useRef, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CheckCircle2, Circle, Loader2 } from "lucide-react";
import { cancelModelDownload, isTauri, openModelPage, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { DownloadProgressEvent } from "../types/ipc";

type SourceTab = "online" | "local";
type StepState = "done" | "active" | "todo";

const SETUP_DONE_KEY = "ks.setupDone";

export function isSetupDone(): boolean {
  try {
    return localStorage.getItem(SETUP_DONE_KEY) === "1";
  } catch {
    return false;
  }
}

function markSetupDone() {
  try {
    localStorage.setItem(SETUP_DONE_KEY, "1");
  } catch {
    /* private mode: the guide just shows again next launch */
  }
}

function gb(bytes: number): string {
  return (bytes / 1_000_000_000).toFixed(1);
}

/**
 * First-run setup, and the "Downloads" page later. Three steps:
 * 1. IndicF5 voice engine (required for local speech),
 * 2. Whisper dictation (optional),
 * 3. Enable a voice (required to generate: it activates the harness).
 */
export function ModelSetupPanel({
  blocking = false,
  onClose,
}: {
  blocking?: boolean;
  onClose?: () => void;
}) {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const voices = useAppStore((state) => state.voices);
  const download = useAppStore((state) => state.download);
  const busy = useAppStore((state) => state.busy);
  const dictation = useAppStore((state) => state.dictation);
  const dictationDownload = useAppStore((state) => state.dictationDownload);
  const startDownload = useAppStore((state) => state.startDownload);
  const stopDownload = useAppStore((state) => state.stopDownload);
  const startDictationDownload = useAppStore((state) => state.startDictationDownload);
  const setNotice = useAppStore((state) => state.setNotice);
  const setSettingsOpen = useAppStore((state) => state.setSettingsOpen);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setAddVoiceOpen = useAppStore((state) => state.setAddVoiceOpen);
  const setModel = useAppStore.setState;
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const tokenRef = useRef<HTMLInputElement>(null);
  const [tab, setTab] = useState<SourceTab>("online");
  const [repo, setRepo] = useState("ai4bharat/IndicF5");
  const [hasTypedToken, setHasTypedToken] = useState(false);

  const cloud = Boolean(settings?.ttsProvider && settings.ttsProvider !== "local");
  const engineReady = model?.state === "ready";
  const engineDownloading = busy === "download";
  const dictationState = dictation?.state ?? "missing";
  const dictationReady = dictationState === "ready";
  const dictationDownloading = dictationState === "downloading";
  const voiceReady = voices.length > 0;
  const canContinue = engineReady || cloud;

  const step1: StepState = engineReady || cloud ? "done" : "active";
  const step2: StepState = dictationReady ? "done" : canContinue ? "active" : "todo";
  const step3: StepState = voiceReady ? "done" : canContinue ? "active" : "todo";

  function readToken(): string {
    return (tokenRef.current?.value ?? "").replace(/\s+/g, "");
  }

  async function onDownload() {
    await startDownload(readToken() || undefined, repo.trim() || undefined);
  }

  async function onImport() {
    if (!isTauri()) return;
    const folder = await open({ directory: true, multiple: false });
    if (typeof folder !== "string") return;
    const { importCustomModel } = await import("../api/tauri");
    try {
      const status = await importCustomModel(folder);
      setModel({ model: status });
      setNotice(t("model.imported"), "ok");
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  function finish() {
    markSetupDone();
    setModelSetupOpen(false);
    onClose?.();
  }

  return (
    <div
      className={
        blocking
          ? "absolute inset-0 z-30 overflow-y-auto bg-ink/92 px-6 py-10 backdrop-blur-md"
          : ""
      }
    >
      <section className="ks-card mx-auto w-full max-w-2xl px-8 py-8">
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="ks-label text-gold">{t("setup.kicker")}</p>
            <h2 className="mt-3 text-2xl font-semibold tracking-tight text-parchment">{t("setup.title")}</h2>
            <p className="mt-2 text-sm leading-relaxed text-muted">{t("setup.intro")}</p>
          </div>
          {onClose && (canContinue || !isTauri()) ? (
            <button
              type="button"
              onClick={canContinue ? finish : onClose}
              className="text-sm text-muted transition hover:text-parchment"
            >
              {t("settings.close")}
            </button>
          ) : null}
        </div>

        <ol className="mt-8 space-y-4">
          {/* Step 1: IndicF5 */}
          <Step
            number={1}
            state={step1}
            title={t("setup.engineTitle")}
            badge={t("setup.required")}
            status={
              cloud && !engineReady
                ? t("setup.engineCloud")
                : engineReady
                  ? t("setup.installed")
                  : engineDownloading
                    ? t("setup.downloading")
                    : t("setup.notInstalled")
            }
          >
            <p>{t("setup.engineBody", { size: "1.4" })}</p>
            {!engineReady ? (
              <>
                <ol className="mt-3 list-decimal space-y-1 pl-5 text-parchment/75">
                  <li>{t("setup.engineStep1")}</li>
                  <li>{t("setup.engineStep2")}</li>
                  <li>{t("setup.engineStep3")}</li>
                  <li>{t("setup.engineStep4")}</li>
                </ol>
                <div className="mt-4 flex gap-2">
                  {(["online", "local"] as const).map((item) => (
                    <button
                      key={item}
                      type="button"
                      onClick={() => setTab(item)}
                      className={`rounded-xl border px-3 py-1.5 text-xs transition ${
                        tab === item
                          ? "border-gold bg-gold/10 text-gold"
                          : "border-white/[0.08] text-parchment/70 hover:border-white/15"
                      }`}
                    >
                      {item === "local" ? t("model.tabLocal") : t("model.tabOnline")}
                    </button>
                  ))}
                </div>
                {tab === "online" ? (
                  <div className="mt-4 space-y-3">
                    <button
                      type="button"
                      className="ks-btn-secondary !px-3 !py-1.5 text-xs"
                      onClick={() => {
                        if (isTauri()) void openModelPage();
                        else window.open("https://huggingface.co/ai4bharat/IndicF5", "_blank", "noopener");
                      }}
                    >
                      {t("model.openModel")}
                    </button>
                    <label className="ks-label block">
                      {t("model.tokenLabel")}
                      <input
                        ref={tokenRef}
                        type="password"
                        placeholder={t("setup.tokenPlaceholder")}
                        autoComplete="off"
                        spellCheck={false}
                        onInput={() => setHasTypedToken(readToken().length > 0)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") {
                            event.preventDefault();
                            void onDownload();
                          }
                        }}
                        className="ks-input mt-2 tracking-normal"
                      />
                    </label>
                    {model?.hasHfToken || hasTypedToken ? (
                      <p className="text-xs text-success">{t("model.tokenSaved")}</p>
                    ) : null}
                    <details className="text-xs text-muted">
                      <summary className="cursor-pointer select-none">{t("setup.advancedRepo")}</summary>
                      <input
                        value={repo}
                        onChange={(event) => setRepo(event.target.value)}
                        placeholder="owner/model-name"
                        className="ks-input mt-2 tracking-normal"
                      />
                    </details>
                    <Progress event={engineDownloading ? download : null} t={t} />
                    {engineDownloading ? (
                      <button type="button" onClick={() => void stopDownload()} className="ks-btn-ghost">
                        {t("model.cancel")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={!repo.trim() || dictationDownloading}
                        onClick={() => void onDownload()}
                        className="ks-btn-primary"
                      >
                        {t("setup.engineDownload", { size: "1.4" })}
                      </button>
                    )}
                  </div>
                ) : (
                  <div className="mt-4 space-y-3">
                    <p>{t("model.localHelp")}</p>
                    <button type="button" onClick={() => void onImport()} className="ks-btn-primary">
                      {t("model.import")}
                    </button>
                    <p className="text-xs text-muted">{t("model.compatNote")}</p>
                  </div>
                )}
                <p className="mt-4 text-xs text-muted">
                  {t("setup.cloudHint")}{" "}
                  <button
                    type="button"
                    className="text-gold underline-offset-2 hover:underline"
                    onClick={() => {
                      setModelSetupOpen(false);
                      setSettingsOpen(true);
                    }}
                  >
                    {t("model.openProviders")}
                  </button>
                </p>
              </>
            ) : null}
          </Step>

          {/* Step 2: Dictation */}
          <Step
            number={2}
            state={step2}
            title={t("setup.dictationTitle")}
            badge={t("setup.optional")}
            status={
              dictationReady
                ? t("setup.installed")
                : dictationDownloading
                  ? t("setup.downloading")
                  : t("setup.notInstalled")
            }
          >
            <p>
              {t("setup.dictationBody", {
                size: gb(dictation?.downloadSizeBytes ?? 1_625_000_000),
              })}
            </p>
            {!dictationReady ? (
              <div className="mt-3 space-y-3">
                <p className="text-xs text-muted">{t("setup.dictationMic")}</p>
                <Progress event={dictationDownloading ? dictationDownload : null} t={t} />
                {dictationDownloading ? (
                  <button type="button" onClick={() => void cancelModelDownload()} className="ks-btn-ghost">
                    {t("model.cancel")}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!isTauri() || engineDownloading}
                    onClick={() => void startDictationDownload()}
                    className="ks-btn-secondary"
                  >
                    {t("setup.dictationDownload", {
                      size: gb(dictation?.downloadSizeBytes ?? 1_625_000_000),
                    })}
                  </button>
                )}
                {engineDownloading ? <p className="text-xs text-muted">{t("setup.oneAtATime")}</p> : null}
              </div>
            ) : (
              <p className="mt-2 text-xs text-muted">{t("setup.dictationHowTo")}</p>
            )}
          </Step>

          {/* Step 3: Enable a voice */}
          <Step
            number={3}
            state={step3}
            title={t("setup.voiceTitle")}
            badge={t("setup.requiredToGenerate")}
            status={voiceReady ? t("setup.voicesReady", { count: voices.length }) : t("setup.voiceNone")}
          >
            <p>{t("setup.voiceBody")}</p>
            <ul className="mt-3 list-disc space-y-1 pl-5 text-parchment/75">
              <li>{t("setup.voiceTip1")}</li>
              <li>{t("setup.voiceTip2")}</li>
              <li>{t("setup.voiceTip3")}</li>
            </ul>
            <button
              type="button"
              disabled={!canContinue}
              onClick={() => setAddVoiceOpen(true)}
              className={`mt-4 ${voiceReady ? "ks-btn-secondary" : "ks-btn-primary"}`}
            >
              {voiceReady ? t("setup.voiceAddAnother") : t("voice.add")}
            </button>
          </Step>
        </ol>

        <div className="mt-8 flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-5">
          <p className="max-w-md text-xs leading-relaxed text-muted">
            {!canContinue
              ? t("setup.footerNeedEngine")
              : voiceReady
                ? t("setup.footerReady")
                : t("setup.footerNoVoice")}
          </p>
          <button type="button" disabled={!canContinue} onClick={finish} className="ks-btn-primary">
            {t("setup.openStudio")}
          </button>
        </div>
      </section>
    </div>
  );
}

function Step({
  number,
  state,
  title,
  badge,
  status,
  children,
}: {
  number: number;
  state: StepState;
  title: string;
  badge: string;
  status: string;
  children: ReactNode;
}) {
  const Icon = state === "done" ? CheckCircle2 : Circle;
  return (
    <li
      className={`rounded-card border px-5 py-4 ${
        state === "active" ? "border-gold/30 bg-gold/[0.04]" : "border-white/[0.06]"
      } ${state === "todo" ? "opacity-55" : ""}`}
    >
      <div className="flex items-start gap-3">
        <Icon
          size={20}
          className={`mt-0.5 shrink-0 ${state === "done" ? "text-success" : state === "active" ? "text-gold" : "text-muted"}`}
        />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-parchment">
              <span className="text-muted">{number}.</span> {title}
              <span className="ml-2 rounded-full border border-white/10 px-2 py-0.5 text-[10px] font-medium uppercase tracking-wide text-muted">
                {badge}
              </span>
            </h3>
            <span className={`text-xs ${state === "done" ? "text-success" : "text-muted"}`}>{status}</span>
          </div>
          <div className="mt-2 text-sm leading-relaxed text-parchment/80">{children}</div>
        </div>
      </div>
    </li>
  );
}

function Progress({
  event,
  t,
}: {
  event: DownloadProgressEvent | null;
  t: (path: string, vars?: Record<string, string | number>) => string;
}) {
  if (!event) return null;
  return (
    <div>
      <div className="ks-progress">
        <div className="ks-progress-fill" style={{ width: `${Math.min(100, event.overallPercent)}%` }} />
      </div>
      <p className="mt-2 flex items-center gap-1.5 text-xs text-parchment/70">
        <Loader2 size={12} className="animate-spin" />
        {Math.floor(event.overallPercent)}%{" · "}
        {t("model.fileCounter", { current: event.fileIndex, total: event.totalFiles })}
        {" · "}
        {t("model.speed", { speed: (event.speedBytesPerSec / (1024 * 1024)).toFixed(1) })}
      </p>
    </div>
  );
}
