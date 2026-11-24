import { useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri, openModelPage, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function ModelSetupPanel({
  blocking = false,
  onClose,
}: {
  blocking?: boolean;
  onClose?: () => void;
}) {
  const settings = useAppStore((state) => state.settings);
  const model = useAppStore((state) => state.model);
  const download = useAppStore((state) => state.download);
  const busy = useAppStore((state) => state.busy);
  const saveToken = useAppStore((state) => state.saveToken);
  const startDownload = useAppStore((state) => state.startDownload);
  const stopDownload = useAppStore((state) => state.stopDownload);
  const setNotice = useAppStore((state) => state.setNotice);
  const setModel = useAppStore.setState;
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const tokenRef = useRef<HTMLInputElement>(null);
  const [hasTypedToken, setHasTypedToken] = useState(false);
  const [saving, setSaving] = useState(false);
  const downloading = busy === "download";

  function readToken(): string {
    return (tokenRef.current?.value ?? "").replace(/\s+/g, "");
  }

  async function onSaveToken() {
    const value = readToken();
    if (!value) {
      setNotice(t("model.needToken"));
      return;
    }
    setSaving(true);
    try {
      await saveToken(value);
      setNotice(t("model.tokenSaved"), "ok");
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setSaving(false);
    }
  }

  async function onDownload() {
    const value = readToken();
    if (!value && !model?.hasHfToken) {
      setNotice(t("model.needToken"));
      return;
    }
    await startDownload(value || undefined);
  }

  async function onImport() {
    if (!isTauri()) return;
    const folder = await open({ directory: true, multiple: false });
    if (typeof folder !== "string") return;
    const { importCustomModel } = await import("../api/tauri");
    try {
      const status = await importCustomModel(folder);
      setModel({ model: status, modelSetupOpen: false });
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  return (
    <div className={blocking ? "absolute inset-0 z-30 grid place-items-center bg-ink/92 px-6" : ""}>
      <section className="w-full max-w-xl border border-white/10 bg-[#171812] px-8 py-8">
        <p className="text-[11px] uppercase tracking-[0.28em] text-gold">{t("model.title")}</p>
        {onClose ? (
          <button type="button" onClick={onClose} className="float-right text-sm text-parchment/60">
            {t("settings.close")}
          </button>
        ) : null}
        <ol className="mt-6 space-y-3 text-sm leading-6 text-parchment/85">
          <li>1. {t("model.step1")}</li>
          <li>2. {t("model.step2")}</li>
          <li>3. {t("model.step3")}</li>
        </ol>
        <button
          type="button"
          className="mt-4 text-sm text-gold underline-offset-4 hover:underline"
          onClick={() => {
            if (isTauri()) void openModelPage();
            else window.open("https://huggingface.co/ai4bharat/IndicF5", "_blank", "noopener");
          }}
        >
          {t("model.openModel")}
        </button>
        <label className="mt-6 block text-xs uppercase tracking-[0.18em] text-parchment/50">
          {t("model.tokenLabel")}
          <input
            ref={tokenRef}
            type="password"
            placeholder={t("model.tokenPlaceholder")}
            autoComplete="off"
            spellCheck={false}
            onInput={() => setHasTypedToken(readToken().length > 0)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                void onDownload();
              }
            }}
            className="mt-2 w-full border border-white/10 bg-ink px-3 py-3 text-sm tracking-normal text-parchment outline-none"
          />
        </label>
        <div className="mt-3 flex gap-3">
          <button
            type="button"
            disabled={saving || downloading || !hasTypedToken}
            onClick={() => void onSaveToken()}
            className="border border-gold/60 px-4 py-2 text-sm text-gold disabled:opacity-40"
          >
            {saving ? t("model.saving") : t("model.saveToken")}
          </button>
          {model?.hasHfToken ? <span className="self-center text-xs text-parchment/50">{t("model.tokenSaved")}</span> : null}
        </div>
        {downloading && download ? (
          <div className="mt-6">
            <div className="h-1.5 bg-white/10">
              <div className="h-full bg-gold" style={{ width: `${Math.min(100, download.overallPercent)}%` }} />
            </div>
            <p className="mt-2 text-xs text-parchment/70">
              {t("model.fileCounter", { current: download.fileIndex, total: download.totalFiles })}
              {" · "}
              {t("model.speed", { speed: (download.speedBytesPerSec / (1024 * 1024)).toFixed(1) })}
            </p>
          </div>
        ) : null}
        <div className="mt-6 flex flex-wrap gap-3">
          {downloading ? (
            <button type="button" onClick={() => void stopDownload()} className="bg-parchment px-4 py-3 text-sm text-ink">
              {t("model.cancel")}
            </button>
          ) : (
            <button
              type="button"
              disabled={saving || downloading}
              onClick={() => void onDownload()}
              className="bg-gold px-4 py-3 text-sm font-medium text-ink disabled:opacity-40"
            >
              {t("model.download")}
            </button>
          )}
          <button type="button" onClick={() => void onImport()} className="border border-white/15 px-4 py-3 text-sm">
            {t("model.import")}
          </button>
        </div>
      </section>
    </div>
  );
}
