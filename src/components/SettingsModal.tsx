import { useState } from "react";
import { toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { AppSettings } from "../types/ipc";

const idleChoices = [
  { minutes: 5, label: "settings.idle5" },
  { minutes: 10, label: "settings.idle10" },
  { minutes: 30, label: "settings.idle30" },
  { minutes: 0, label: "settings.idleNever" },
] as const;

export function SettingsModal() {
  const open = useAppStore((state) => state.settingsOpen);
  const settings = useAppStore((state) => state.settings);
  const setOpen = useAppStore((state) => state.setSettingsOpen);
  const saveSettings = useAppStore((state) => state.saveSettings);
  const saveToken = useAppStore((state) => state.saveToken);
  const clearToken = useAppStore((state) => state.clearToken);
  const unload = useAppStore((state) => state.unload);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setNotice = useAppStore((state) => state.setNotice);
  const [token, setToken] = useState("");
  if (!open || !settings) return null;
  const language = settings.uiLanguage;
  const t = (path: string) => translate(language, path);

  async function patch(next: Partial<AppSettings>) {
    try {
      await saveSettings(next);
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  return (
    <div className="absolute inset-0 z-40 grid place-items-center bg-black/60 px-6">
      <section className="max-h-[90%] w-full max-w-lg overflow-y-auto border border-white/10 bg-[#171812] p-6">
        <div className="flex items-center justify-between">
          <h2 className="text-xl font-medium">{t("settings.title")}</h2>
          <button type="button" onClick={() => setOpen(false)} className="text-sm text-parchment/60">
            {t("settings.close")}
          </button>
        </div>
        <fieldset className="mt-6">
          <legend className="text-xs uppercase tracking-[0.16em] text-parchment/50">{t("settings.compute")}</legend>
          <div className="mt-3 flex gap-2">
            {(["auto", "cpu"] as const).map((device) => (
              <button
                key={device}
                type="button"
                onClick={() => void patch({ computeDevice: device })}
                className={`border px-3 py-2 text-sm ${settings.computeDevice === device ? "border-gold text-gold" : "border-white/15"}`}
              >
                {device === "auto" ? t("settings.auto") : t("settings.cpu")}
              </button>
            ))}
          </div>
        </fieldset>
        <fieldset className="mt-6">
          <legend className="text-xs uppercase tracking-[0.16em] text-parchment/50">{t("settings.idle")}</legend>
          <div className="mt-3 flex flex-wrap gap-2">
            {idleChoices.map((choice) => (
              <button
                key={choice.minutes}
                type="button"
                onClick={() => void patch({ idleUnloadMinutes: choice.minutes })}
                className={`border px-3 py-2 text-sm ${settings.idleUnloadMinutes === choice.minutes ? "border-gold text-gold" : "border-white/15"}`}
              >
                {t(choice.label)}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => void unload().catch((error: unknown) => setNotice(toAppError(error).message))}
            className="mt-3 border border-white/15 px-3 py-2 text-sm"
          >
            {t("settings.unloadNow")}
          </button>
        </fieldset>
        <fieldset className="mt-6">
          <legend className="text-xs uppercase tracking-[0.16em] text-parchment/50">{t("settings.language")}</legend>
          <div className="mt-3 flex gap-2">
            <button
              type="button"
              onClick={() => void patch({ uiLanguage: "en" })}
              className={`border px-3 py-2 text-sm ${language === "en" ? "border-gold text-gold" : "border-white/15"}`}
            >
              {t("settings.english")}
            </button>
            <button
              type="button"
              onClick={() => void patch({ uiLanguage: "ta" })}
              className={`border px-3 py-2 text-sm ${language === "ta" ? "border-gold text-gold" : "border-white/15"}`}
            >
              {t("settings.tamil")}
            </button>
          </div>
        </fieldset>
        <div className="mt-6">
          <p className="text-xs uppercase tracking-[0.16em] text-parchment/50">{t("settings.token")}</p>
          <input
            type="password"
            value={token}
            onChange={(event) => setToken(event.target.value)}
            className="mt-2 w-full border border-white/10 bg-ink px-3 py-3 text-sm outline-none"
          />
          <div className="mt-3 flex gap-2">
            <button
              type="button"
              onClick={() => {
                void saveToken(token)
                  .then(() => setToken(""))
                  .catch((error: unknown) => setNotice(toAppError(error).message));
              }}
              className="border border-white/15 px-3 py-2 text-sm"
            >
              {t("settings.updateToken")}
            </button>
            <button
              type="button"
              onClick={() => void clearToken().catch((error: unknown) => setNotice(toAppError(error).message))}
              className="border border-white/15 px-3 py-2 text-sm"
            >
              {t("settings.clearToken")}
            </button>
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                setModelSetupOpen(true);
              }}
              className="border border-gold/40 px-3 py-2 text-sm text-gold"
            >
              {t("model.title")}
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}
