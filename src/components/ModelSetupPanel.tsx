import { useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri, openModelPage, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

type SourceTab = "local" | "online";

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
  const startDownload = useAppStore((state) => state.startDownload);
  const stopDownload = useAppStore((state) => state.stopDownload);
  const setNotice = useAppStore((state) => state.setNotice);
  const setSettingsOpen = useAppStore((state) => state.setSettingsOpen);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setModel = useAppStore.setState;
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const tokenRef = useRef<HTMLInputElement>(null);
  const [tab, setTab] = useState<SourceTab>("local");
  const [repo, setRepo] = useState("ai4bharat/IndicF5");
  const [hasTypedToken, setHasTypedToken] = useState(false);
  const downloading = busy === "download";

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
      setModel({ model: status, modelSetupOpen: false });
      setNotice(t("model.imported"), "ok");
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  return (
    <div
      className={
        blocking ? "absolute inset-0 z-30 grid place-items-center bg-ink/92 px-6 backdrop-blur-md" : ""
      }
    >
      <section className="ks-card w-full max-w-xl px-8 py-8">
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="ks-label text-gold">{t("model.title")}</p>
            <h2 className="mt-3 text-2xl font-semibold tracking-tight text-parchment">
              {t("model.hero")}
            </h2>
            <p className="mt-2 text-sm leading-relaxed text-muted">{t("model.byomBody")}</p>
          </div>
          {onClose ? (
            <button
              type="button"
              onClick={onClose}
              className="text-sm text-muted transition hover:text-parchment"
            >
              {t("settings.close")}
            </button>
          ) : null}
        </div>

        <div className="mt-6 flex gap-2">
          {(["local", "online"] as const).map((item) => (
            <button
              key={item}
              type="button"
              onClick={() => setTab(item)}
              className={`rounded-xl border px-4 py-2 text-sm transition ${
                tab === item
                  ? "border-gold bg-gold/10 text-gold"
                  : "border-white/[0.08] text-parchment/70 hover:border-white/15"
              }`}
            >
              {item === "local" ? t("model.tabLocal") : t("model.tabOnline")}
            </button>
          ))}
        </div>

        {tab === "local" ? (
          <div className="mt-6 space-y-4">
            <p className="text-sm leading-relaxed text-parchment/75">{t("model.localHelp")}</p>
            <button type="button" onClick={() => void onImport()} className="ks-btn-primary w-full">
              {t("model.import")}
            </button>
            <p className="text-xs leading-relaxed text-muted">{t("model.compatNote")}</p>
          </div>
        ) : (
          <div className="mt-6 space-y-4">
            <p className="text-sm leading-relaxed text-parchment/75">{t("model.onlineHelp")}</p>
            <label className="ks-label block">
              {t("model.repoLabel")}
              <input
                value={repo}
                onChange={(event) => setRepo(event.target.value)}
                placeholder="owner/model-name"
                className="ks-input mt-2 tracking-normal"
              />
            </label>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => setRepo("ai4bharat/IndicF5")}
                className="ks-btn-ghost !px-3 !py-1.5 text-xs"
              >
                IndicF5
              </button>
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
            </div>
            <label className="ks-label block">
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
                className="ks-input mt-2 tracking-normal"
              />
            </label>
            <p className="text-xs text-muted">{t("model.tokenOptional")}</p>
            {model?.hasHfToken || hasTypedToken ? (
              <p className="text-xs text-success">{t("model.tokenSaved")}</p>
            ) : null}
            {downloading && download ? (
              <div>
                <div className="ks-progress">
                  <div
                    className="ks-progress-fill"
                    style={{ width: `${Math.min(100, download.overallPercent)}%` }}
                  />
                </div>
                <p className="mt-2 text-xs text-parchment/70">
                  {t("model.fileCounter", {
                    current: download.fileIndex,
                    total: download.totalFiles,
                  })}
                  {" · "}
                  {t("model.speed", {
                    speed: (download.speedBytesPerSec / (1024 * 1024)).toFixed(1),
                  })}
                </p>
              </div>
            ) : null}
            <div className="flex flex-wrap gap-3">
              {downloading ? (
                <button type="button" onClick={() => void stopDownload()} className="ks-btn-ghost">
                  {t("model.cancel")}
                </button>
              ) : (
                <button
                  type="button"
                  disabled={!repo.trim()}
                  onClick={() => void onDownload()}
                  className="ks-btn-primary"
                >
                  {t("model.download")}
                </button>
              )}
            </div>
            <p className="text-xs leading-relaxed text-muted">{t("model.compatNote")}</p>
          </div>
        )}

        <div className="mt-8 rounded-card border border-gold/20 bg-gradient-to-br from-gold/15 to-transparent p-5">
          <p className="ks-label text-gold">{t("model.cloudTitle")}</p>
          <p className="mt-2 text-sm leading-relaxed text-parchment/70">{t("model.cloudBody")}</p>
          <button
            type="button"
            onClick={() => {
              setModelSetupOpen(false);
              setSettingsOpen(true);
            }}
            className="ks-btn-secondary mt-4"
          >
            {t("model.openProviders")}
          </button>
        </div>

        <div className="mt-6 border-t border-white/[0.06] pt-5">
          <p className="ks-label">{t("model.harnessNoteTitle")}</p>
          <p className="mt-2 text-sm leading-relaxed text-muted">{t("model.harnessNoteBody")}</p>
        </div>
      </section>
    </div>
  );
}
