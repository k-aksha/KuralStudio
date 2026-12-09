import { useEffect, useRef, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { AlertTriangle, ArrowLeft, ArrowRight, Check, CheckCircle2, Loader2, X, XCircle } from "lucide-react";
import lockup from "../assets/kural-lockup.png";
import {
  cancelModelDownload,
  checkHfAccess,
  getDiagnostics,
  isTauri,
  openModelPage,
  toAppError,
} from "../api/tauri";
import { translate, type Language } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import { runtimeReady, useSetupStore } from "../store/useSetupStore";
import type { DownloadProgressEvent, HfAccess, RuntimeProgress } from "../types/ipc";

type SourceTab = "online" | "local";
type StepId = "welcome" | "runtime" | "engine" | "dictation" | "voice";
type Translate = (path: string, vars?: Record<string, string | number>) => string;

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

const UI_LANGUAGES: Array<{ value: Language; label: string }> = [
  { value: "en", label: "English" },
  { value: "ta", label: "தமிழ்" },
  { value: "hi", label: "हिन्दी" },
  { value: "kn", label: "ಕನ್ನಡ" },
  { value: "ml", label: "മലയാളം" },
  { value: "te", label: "తెలుగు" },
];

/**
 * First-run onboarding, and the "Downloads & setup" page later: a full page
 * with a horizontal stepper, one step at a time.
 * Welcome (consent) → voice engine (when needed) → IndicF5 voice model →
 * dictation (optional) → enable a voice (activates the harness).
 */
export function ModelSetupPanel({ onClose }: { onClose?: () => void }) {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const voices = useAppStore((state) => state.voices);
  const download = useAppStore((state) => state.download);
  const busy = useAppStore((state) => state.busy);
  const dictation = useAppStore((state) => state.dictation);
  const dictationDownload = useAppStore((state) => state.dictationDownload);
  const agree = useAppStore((state) => state.agree);
  const saveSettings = useAppStore((state) => state.saveSettings);
  const startDownload = useAppStore((state) => state.startDownload);
  const stopDownload = useAppStore((state) => state.stopDownload);
  const startDictationDownload = useAppStore((state) => state.startDictationDownload);
  const setNotice = useAppStore((state) => state.setNotice);
  const setSettingsOpen = useAppStore((state) => state.setSettingsOpen);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setAddVoiceOpen = useAppStore((state) => state.setAddVoiceOpen);
  const setModel = useAppStore.setState;
  const language = settings?.uiLanguage ?? "en";
  const t: Translate = (path, vars) => translate(language, path, vars);
  const tokenRef = useRef<HTMLInputElement>(null);
  const [tab, setTab] = useState<SourceTab>("online");
  const [repo, setRepo] = useState("ai4bharat/IndicF5");
  const [hasTypedToken, setHasTypedToken] = useState(false);
  const [access, setAccess] = useState<HfAccess | null>(null);
  const [checking, setChecking] = useState(false);
  const [agreeing, setAgreeing] = useState(false);
  // The step the user moved to; until they move, the page follows the first
  // unfinished step (so it advances by itself as installs complete).
  const [picked, setPicked] = useState<StepId | null>(null);
  const [firstRun] = useState(() => !isSetupDone());
  const preflight = useSetupStore((state) => state.preflight);
  const runtime = useSetupStore((state) => state.runtime);
  const runtimeProgress = useSetupStore((state) => state.runtimeProgress);
  const runtimeError = useSetupStore((state) => state.runtimeError);
  const refreshSetup = useSetupStore((state) => state.refresh);
  const installRuntime = useSetupStore((state) => state.installRuntime);
  const cancelRuntime = useSetupStore((state) => state.cancelRuntime);

  useEffect(() => {
    void refreshSetup();
  }, [refreshSetup]);

  const consented = settings?.consentAccepted === true;
  const cloud = Boolean(settings?.ttsProvider && settings.ttsProvider !== "local");
  const engineReady = model?.state === "ready";
  const engineDownloading = busy === "download";
  const dictationState = dictation?.state ?? "missing";
  const dictationReady = dictationState === "ready";
  const dictationDownloading = dictationState === "downloading";
  const voiceReady = voices.length > 0;
  const runtimeOk = runtimeReady(runtime);
  const runtimeInstalling = runtime?.state === "installing" || runtimeProgress != null;
  const blocked = preflight?.checks.some((check) => check.level === "block") ?? false;
  const canContinue = (engineReady && runtimeOk) || cloud;

  const steps: StepId[] = [
    ...(firstRun || !consented ? (["welcome"] as const) : []),
    ...(runtime?.needed ? (["runtime"] as const) : []),
    "engine",
    "dictation",
    "voice",
  ];
  const done: Record<StepId, boolean> = {
    welcome: consented,
    runtime: runtimeOk || cloud,
    engine: engineReady || cloud,
    dictation: dictationReady,
    voice: voiceReady,
  };
  const working: Record<StepId, boolean> = {
    welcome: agreeing,
    runtime: runtimeInstalling,
    engine: engineDownloading,
    dictation: dictationDownloading,
    voice: false,
  };
  // Whether the user may move past a step. The model may download while the
  // engine installs, and dictation is optional.
  const canLeave: Record<StepId, boolean> = {
    welcome: consented,
    runtime: done.runtime || runtimeInstalling,
    engine: done.engine,
    dictation: true,
    voice: true,
  };
  const optional: Record<StepId, boolean> = {
    welcome: false,
    runtime: false,
    engine: false,
    dictation: true,
    voice: false,
  };
  const reachable = (index: number) => steps.slice(0, index).every((id) => canLeave[id]);
  const firstOpen = steps.find((id) => !done[id] && !optional[id]) ?? steps[steps.length - 1];
  const current = picked && steps.includes(picked) ? picked : firstOpen;
  const index = steps.indexOf(current);
  const last = index === steps.length - 1;

  function go(id: StepId) {
    setPicked(id);
  }

  async function onCheckToken() {
    setChecking(true);
    try {
      setAccess(await checkHfAccess(readToken() || undefined));
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setChecking(false);
    }
  }

  async function onCopyDiagnostics() {
    try {
      const report = await getDiagnostics();
      await navigator.clipboard.writeText(report);
      setNotice(t("setup.diagnosticsCopied"), "ok");
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  function readToken(): string {
    return (tokenRef.current?.value ?? "").replace(/\s+/g, "");
  }

  async function onDownload() {
    setAccess(null);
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

  async function onAgree() {
    setAgreeing(true);
    try {
      await agree();
      setPicked(null);
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setAgreeing(false);
    }
  }

  function finish() {
    markSetupDone();
    setModelSetupOpen(false);
    onClose?.();
  }

  function next() {
    if (current === "welcome" && !consented) {
      void onAgree();
      return;
    }
    if (last) {
      finish();
      return;
    }
    go(steps[index + 1]);
  }

  const labels: Record<StepId, string> = {
    welcome: t("setup.stepWelcome"),
    runtime: t("setup.stepRuntime"),
    engine: t("setup.stepModel"),
    dictation: t("setup.stepDictation"),
    voice: t("setup.stepVoice"),
  };
  const closable = Boolean(onClose) && consented && (canContinue || !isTauri());

  const preflightNotes =
    (current === "runtime" || current === "engine") &&
    preflight &&
    preflight.checks.some((check) => check.level !== "ok") ? (
      <div className="mb-6 rounded-card border border-white/[0.08] px-5 py-4">
        <div className="flex items-center justify-between gap-3">
          <p className="ks-label">{t("setup.preflightTitle")}</p>
          <button
            type="button"
            onClick={() => void refreshSetup()}
            className="text-xs text-muted transition hover:text-parchment"
          >
            {t("setup.preflightRecheck")}
          </button>
        </div>
        <ul className="mt-3 space-y-2">
          {preflight.checks
            .filter((check) => check.level !== "ok")
            .map((check) => (
              <li key={check.id} className="flex items-start gap-2 text-sm leading-relaxed">
                {check.level === "block" ? (
                  <XCircle size={16} className="mt-0.5 shrink-0 text-danger" />
                ) : (
                  <AlertTriangle size={16} className="mt-0.5 shrink-0 text-gold" />
                )}
                <span className={check.level === "block" ? "text-[#ffb4b4]" : "text-parchment/80"}>
                  {check.message}
                </span>
              </li>
            ))}
        </ul>
      </div>
    ) : null;

  return (
    <div className="absolute inset-0 z-30 flex flex-col bg-ink">
      <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_top_right,rgba(255,107,0,0.08),transparent_42%)]" />

      {/* Header: brand, stepper, close */}
      <header className="relative shrink-0 border-b border-white/[0.06] px-8 pb-5 pt-6">
        <div className="flex items-center justify-between gap-4">
          <img src={lockup} alt={t("appName")} className="h-7 w-auto object-contain" draggable={false} />
          <p className="ks-label hidden text-muted sm:block">
            {firstRun ? t("setup.title") : t("setup.kicker")}
          </p>
          {closable ? (
            <button
              type="button"
              onClick={canContinue ? finish : onClose}
              aria-label={t("settings.close")}
              title={t("settings.close")}
              className="ks-icon-btn"
            >
              <X size={16} />
            </button>
          ) : (
            <span className="w-9" />
          )}
        </div>
        <Stepper
          steps={steps}
          current={current}
          labels={labels}
          done={done}
          working={working}
          optional={optional}
          reachable={reachable}
          onPick={go}
          t={t}
        />
      </header>

      {/* One step at a time */}
      <div className="relative min-h-0 flex-1 overflow-y-auto">
        <section className="mx-auto w-full max-w-2xl px-8 py-10" aria-live="polite">
          {preflightNotes}
          <p className="ks-label text-gold">
            {t("setup.stepOf", { n: index + 1, total: steps.length })}
            {optional[current] ? ` · ${t("setup.optional")}` : ""}
          </p>

          {current === "welcome" ? (
            <StepBody title={t("consent.title")} status={consented ? t("setup.agreed") : null}>
              <p>{t("consent.body")}</p>
              <div className="mt-8">
                <p className="ks-label">{t("settings.language")}</p>
                <div className="mt-3 flex flex-wrap gap-2" role="radiogroup" aria-label={t("settings.language")}>
                  {UI_LANGUAGES.map((option) => (
                    <button
                      key={option.value}
                      type="button"
                      role="radio"
                      aria-checked={language === option.value}
                      onClick={() => void saveSettings({ uiLanguage: option.value })}
                      className={`rounded-xl border px-4 py-2 text-sm transition ${
                        language === option.value
                          ? "border-gold bg-gold/10 text-gold"
                          : "border-white/[0.08] text-parchment/75 hover:border-white/20"
                      }`}
                    >
                      {option.label}
                    </button>
                  ))}
                </div>
              </div>
            </StepBody>
          ) : null}

          {current === "runtime" ? (
            <StepBody
              title={t("setup.runtimeTitle")}
              badge={t("setup.required")}
              status={
                runtime?.state === "ready"
                  ? t("setup.installed")
                  : runtimeInstalling
                    ? t("setup.runtimeInstalling")
                    : null
              }
            >
              {runtime?.state === "unsupported" ? (
                <p>{t("setup.runtimeUnsupported")}</p>
              ) : runtime?.state === "ready" ? (
                <div className="space-y-3">
                  <p>{t("setup.runtimeReadyBody")}</p>
                  <div className="flex flex-wrap items-center gap-3">
                    <p className="text-xs text-muted">{t("setup.runtimeRepairHint")}</p>
                    <button
                      type="button"
                      disabled={runtimeInstalling}
                      onClick={() => void installRuntime(true)}
                      className="ks-btn-ghost !px-3 !py-1.5 text-xs"
                    >
                      {t("setup.runtimeRepair")}
                    </button>
                  </div>
                </div>
              ) : (
                <div className="space-y-4">
                  <p>{t("setup.runtimeBody", { size: gb(runtime?.downloadBytes ?? 1_150_000_000) })}</p>
                  <RuntimeBar progress={runtimeProgress} t={t} />
                  {runtimeError ? <p className="text-xs text-[#ffb4b4]">{runtimeError}</p> : null}
                  {runtimeInstalling ? (
                    <>
                      <p className="text-xs text-muted">{t("setup.runtimeKeepOpen")}</p>
                      <p className="text-xs text-muted">{t("setup.runtimeMoveOn")}</p>
                      <button type="button" onClick={() => void cancelRuntime()} className="ks-btn-ghost">
                        {t("model.cancel")}
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      disabled={blocked}
                      onClick={() => void installRuntime(false)}
                      className="ks-btn-primary"
                    >
                      {t("setup.runtimeInstall", { size: gb(runtime?.downloadBytes ?? 1_150_000_000) })}
                    </button>
                  )}
                </div>
              )}
            </StepBody>
          ) : null}

          {current === "engine" ? (
            <StepBody
              title={t("setup.engineTitle")}
              badge={t("setup.required")}
              status={
                cloud && !engineReady
                  ? t("setup.engineCloud")
                  : engineReady
                    ? t("setup.installed")
                    : engineDownloading
                      ? t("setup.downloading")
                      : null
              }
            >
              <p>{t("setup.engineBody", { size: "1.4" })}</p>
              {!engineReady ? (
                <>
                  <ol className="mt-4 list-decimal space-y-1.5 pl-5 text-parchment/75">
                    <li>{t("setup.engineStep1")}</li>
                    <li>{t("setup.engineStep2")}</li>
                    <li>{t("setup.engineStep3")}</li>
                    <li>{t("setup.engineStep4")}</li>
                  </ol>
                  <div className="mt-5 flex gap-2">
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
                          onInput={() => {
                            setHasTypedToken(readToken().length > 0);
                            setAccess(null);
                          }}
                          onKeyDown={(event) => {
                            if (event.key === "Enter") {
                              event.preventDefault();
                              void onDownload();
                            }
                          }}
                          className="ks-input mt-2 tracking-normal"
                        />
                      </label>
                      {access ? (
                        <p
                          className={`flex items-start gap-1.5 text-xs leading-relaxed ${
                            access.status === "ok" ? "text-success" : "text-[#ffb4b4]"
                          }`}
                          aria-live="polite"
                        >
                          {access.status === "ok" ? (
                            <CheckCircle2 size={14} className="mt-px shrink-0" />
                          ) : (
                            <AlertTriangle size={14} className="mt-px shrink-0" />
                          )}
                          {access.message}
                        </p>
                      ) : model?.hasHfToken || hasTypedToken ? (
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
                          {t("setup.pause")}
                        </button>
                      ) : (
                        <div className="flex flex-wrap gap-2">
                          <button
                            type="button"
                            disabled={checking || !isTauri() || (!hasTypedToken && !model?.hasHfToken)}
                            onClick={() => void onCheckToken()}
                            className="ks-btn-secondary"
                          >
                            {checking ? t("setup.tokenChecking") : t("setup.tokenCheck")}
                          </button>
                          <button
                            type="button"
                            disabled={!repo.trim() || dictationDownloading || blocked}
                            onClick={() => void onDownload()}
                            className="ks-btn-primary"
                          >
                            {t("setup.engineDownload", { size: "1.4" })}
                          </button>
                        </div>
                      )}
                      {runtime?.needed && !runtimeOk && !engineDownloading ? (
                        <p className="text-xs text-muted">{t("setup.needRuntimeFirst")}</p>
                      ) : null}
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
                  <p className="mt-6 text-xs text-muted">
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
            </StepBody>
          ) : null}

          {current === "dictation" ? (
            <StepBody
              title={t("setup.dictationTitle")}
              badge={t("setup.optional")}
              status={dictationReady ? t("setup.installed") : dictationDownloading ? t("setup.downloading") : null}
            >
              <p>
                {t("setup.dictationBody", {
                  size: gb(dictation?.downloadSizeBytes ?? 1_625_000_000),
                })}
              </p>
              {!dictationReady ? (
                <div className="mt-4 space-y-3">
                  <p className="text-xs text-muted">{t("setup.dictationMic")}</p>
                  <Progress event={dictationDownloading ? dictationDownload : null} t={t} />
                  {dictationDownloading ? (
                    <button type="button" onClick={() => void cancelModelDownload()} className="ks-btn-ghost">
                      {t("setup.pause")}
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
                <p className="mt-3 text-xs text-muted">{t("setup.dictationHowTo")}</p>
              )}
            </StepBody>
          ) : null}

          {current === "voice" ? (
            <StepBody
              title={t("setup.voiceTitle")}
              badge={t("setup.requiredToGenerate")}
              status={voiceReady ? t("setup.voicesReady", { count: voices.length }) : null}
            >
              <p>{t("setup.voiceBody")}</p>
              <ul className="mt-4 list-disc space-y-1.5 pl-5 text-parchment/75">
                <li>{t("setup.voiceTip1")}</li>
                <li>{t("setup.voiceTip2")}</li>
                <li>{t("setup.voiceTip3")}</li>
              </ul>
              <button
                type="button"
                disabled={!canContinue}
                onClick={() => setAddVoiceOpen(true)}
                className={`mt-6 ${voiceReady ? "ks-btn-secondary" : "ks-btn-primary"}`}
              >
                {voiceReady ? t("setup.voiceAddAnother") : t("voice.add")}
              </button>
            </StepBody>
          ) : null}
        </section>
      </div>

      {/* Footer: back, hint, next */}
      <footer className="relative shrink-0 border-t border-white/[0.06] bg-ink/80 px-8 py-4 backdrop-blur">
        <div className="mx-auto flex w-full max-w-4xl items-center justify-between gap-4">
          <div className="flex min-w-0 items-center gap-4">
            {index > 0 ? (
              <button
                type="button"
                onClick={() => go(steps[index - 1])}
                className="ks-btn-ghost inline-flex items-center gap-1.5"
              >
                <ArrowLeft size={14} />
                {t("setup.back")}
              </button>
            ) : null}
            <div className="min-w-0">
              <p className="text-xs leading-relaxed text-muted">{footerHint()}</p>
              {isTauri() && current !== "welcome" ? (
                <button
                  type="button"
                  onClick={() => void onCopyDiagnostics()}
                  className="text-xs text-muted underline-offset-2 transition hover:text-parchment hover:underline"
                >
                  {t("setup.diagnostics")}
                </button>
              ) : null}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {optional[current] && !done[current] && !last ? (
              <button type="button" onClick={() => go(steps[index + 1])} className="ks-btn-ghost">
                {t("setup.skip")}
              </button>
            ) : null}
            <button
              type="button"
              disabled={
                agreeing ||
                (current === "welcome" ? false : last ? !canContinue : !canLeave[current])
              }
              onClick={next}
              className="ks-btn-primary inline-flex items-center gap-1.5"
            >
              {current === "welcome" && !consented
                ? t("consent.agree")
                : last
                  ? firstRun
                    ? t("setup.openStudio")
                    : t("setup.done")
                  : t("setup.next")}
              {!last && !(current === "welcome" && !consented) ? <ArrowRight size={14} /> : null}
            </button>
          </div>
        </div>
      </footer>
    </div>
  );

  function footerHint(): string {
    if (current === "welcome") return consented ? t("setup.welcomeAgreed") : t("setup.welcomeHint");
    if (!canLeave[current]) {
      return current === "runtime" ? t("setup.footerNeedRuntime") : t("setup.footerNeedEngine");
    }
    if (last) return canContinue ? (voiceReady ? t("setup.footerReady") : t("setup.footerNoVoice")) : t("setup.footerNeedEngine");
    return done[current] ? t("setup.stepDone") : optional[current] ? t("setup.footerOptional") : "";
  }
}

function Stepper({
  steps,
  current,
  labels,
  done,
  working,
  optional,
  reachable,
  onPick,
  t,
}: {
  steps: StepId[];
  current: StepId;
  labels: Record<StepId, string>;
  done: Record<StepId, boolean>;
  working: Record<StepId, boolean>;
  optional: Record<StepId, boolean>;
  reachable: (index: number) => boolean;
  onPick: (id: StepId) => void;
  t: Translate;
}) {
  return (
    <nav aria-label={t("setup.stepsLabel")} className="mx-auto mt-6 w-full max-w-4xl">
      <ol className="flex items-start">
        {steps.map((id, index) => {
          const isCurrent = id === current;
          const isDone = done[id];
          const canPick = !isCurrent && reachable(index);
          const state = isDone ? "done" : isCurrent ? "current" : "todo";
          return (
            <li key={id} className="relative flex flex-1 flex-col items-center">
              {/* connector to the previous step */}
              {index > 0 ? (
                <span
                  aria-hidden
                  className={`absolute right-1/2 top-4 h-0.5 w-full -translate-y-1/2 rounded-full ${
                    done[steps[index - 1]] ? "bg-success/60" : "bg-white/[0.08]"
                  }`}
                />
              ) : null}
              <button
                type="button"
                disabled={!canPick}
                onClick={() => onPick(id)}
                aria-current={isCurrent ? "step" : undefined}
                aria-label={`${index + 1}. ${labels[id]}${isDone ? ` (${t("setup.stepDoneShort")})` : ""}`}
                className="group relative z-10 flex flex-col items-center gap-2 disabled:cursor-default"
              >
                <span
                  className={`grid h-8 w-8 place-items-center rounded-full border-2 text-sm font-semibold transition ${
                    state === "done"
                      ? "border-success bg-success text-ink"
                      : state === "current"
                        ? "border-gold bg-gold text-ink shadow-glow"
                        : "border-white/15 bg-ink text-muted"
                  } ${isCurrent && isDone ? "ring-2 ring-gold ring-offset-2 ring-offset-ink" : ""} ${
                    canPick ? "group-hover:border-gold/70" : ""
                  }`}
                >
                  {working[id] ? (
                    <Loader2 size={15} className="animate-spin" />
                  ) : isDone ? (
                    <Check size={16} strokeWidth={3} />
                  ) : (
                    index + 1
                  )}
                </span>
                <span
                  className={`max-w-[9rem] text-center text-xs leading-tight ${
                    isCurrent ? "font-semibold text-parchment" : isDone ? "text-parchment/80" : "text-muted"
                  } ${canPick ? "group-hover:text-parchment" : ""}`}
                >
                  {labels[id]}
                </span>
                {optional[id] ? (
                  <span className="-mt-1 text-[10px] uppercase tracking-wide text-muted">{t("setup.optional")}</span>
                ) : null}
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

function StepBody({
  title,
  badge,
  status,
  children,
}: {
  title: string;
  badge?: string;
  status: string | null;
  children: ReactNode;
}) {
  return (
    <div className="mt-3">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-2xl font-semibold tracking-tight text-parchment">{title}</h2>
        {badge ? (
          <span className="rounded-full border border-white/10 px-2 py-0.5 text-[10px] font-medium uppercase tracking-wide text-muted">
            {badge}
          </span>
        ) : null}
        {status ? (
          <span className="inline-flex items-center gap-1 text-xs text-success">
            <CheckCircle2 size={14} />
            {status}
          </span>
        ) : null}
      </div>
      <div className="mt-4 text-[15px] leading-7 text-parchment/80">{children}</div>
    </div>
  );
}

function Progress({ event, t }: { event: DownloadProgressEvent | null; t: Translate }) {
  if (!event) return null;
  const phase = event.phase ?? "downloading";
  return (
    <div>
      <div className="ks-progress">
        <div className="ks-progress-fill" style={{ width: `${Math.min(100, event.overallPercent)}%` }} />
      </div>
      <p
        className={`mt-2 flex items-center gap-1.5 text-xs ${phase === "retrying" ? "text-gold" : "text-parchment/70"}`}
        aria-live="polite"
      >
        <Loader2 size={12} className="animate-spin" />
        {Math.floor(event.overallPercent)}%{" · "}
        {t("model.fileCounter", { current: event.fileIndex, total: event.totalFiles })}
        {" · "}
        {phase === "retrying"
          ? t("setup.retrying", { secs: event.retryInSecs ?? 0 })
          : phase === "verifying"
            ? t("setup.verifying")
            : t("model.speed", { speed: (event.speedBytesPerSec / (1024 * 1024)).toFixed(1) })}
      </p>
    </div>
  );
}

function RuntimeBar({ progress, t }: { progress: RuntimeProgress | null; t: Translate }) {
  if (!progress) return null;
  return (
    <div>
      <div className="ks-progress">
        <div className="ks-progress-fill" style={{ width: `${Math.min(100, Math.max(2, progress.percent))}%` }} />
      </div>
      <p className="mt-2 flex items-center gap-1.5 text-xs text-parchment/70" aria-live="polite">
        <Loader2 size={12} className="animate-spin" />
        {Math.floor(progress.percent)}%{" · "}
        {t(`setup.runtimeStage_${progress.stage}`)}
      </p>
    </div>
  );
}
