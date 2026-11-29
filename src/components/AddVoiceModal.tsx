import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { createVoiceProfile, isTauri, previewValidateAudio, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { AudioValidationResult } from "../types/ipc";

const SCRIPT_LANGUAGES = [
  { id: "ta", label: "voice.tamil" },
  { id: "hi", label: "voice.hindi" },
  { id: "kn", label: "voice.kannada" },
  { id: "ml", label: "voice.malayalam" },
  { id: "te", label: "voice.telugu" },
] as const;

export function AddVoiceModal() {
  const openModal = useAppStore((state) => state.addVoiceOpen);
  const setOpen = useAppStore((state) => state.setAddVoiceOpen);
  const settings = useAppStore((state) => state.settings);
  const refreshVoices = useAppStore((state) => state.refreshVoices);
  const setSelectedVoiceId = useAppStore((state) => state.setSelectedVoiceId);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const [name, setName] = useState("");
  const [scriptLanguage, setScriptLanguage] = useState<(typeof SCRIPT_LANGUAGES)[number]["id"]>("ta");
  const [refText, setRefText] = useState("");
  const [path, setPath] = useState("");
  const [report, setReport] = useState<AudioValidationResult | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!openModal || !isTauri()) return;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop" && event.payload.paths[0]) {
          void inspect(event.payload.paths[0]);
        }
      })
      .then((stop) => {
        unlisten = stop;
      });
    return () => unlisten?.();
  }, [openModal]);

  if (!openModal) return null;

  async function inspect(source: string) {
    setPath(source);
    try {
      setReport(await previewValidateAudio(source));
    } catch (error) {
      setReport(null);
      setNotice(toAppError(error).message);
    }
  }

  async function chooseFile() {
    if (!isTauri()) return;
    const selected = await open({
      multiple: false,
      filters: [{ name: "Audio", extensions: ["wav", "mp3", "m4a", "flac", "ogg"] }],
    });
    if (typeof selected === "string") await inspect(selected);
  }

  async function save() {
    setSaving(true);
    try {
      const profile = await createVoiceProfile(name, path, refText, scriptLanguage);
      await refreshVoices();
      setSelectedVoiceId(profile.id);
      setOpen(false);
      setName("");
      setScriptLanguage("ta");
      setRefText("");
      setPath("");
      setReport(null);
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setSaving(false);
    }
  }

  const seconds = report ? report.durationSec.toFixed(1) : "";
  const quality = !report
    ? ""
    : !report.isValid
      ? t("voice.invalid")
      : report.durationSec < 5
        ? t("voice.short", { seconds })
        : report.durationSec > 12
          ? t("voice.long", { seconds })
          : t("voice.optimal", { seconds });

  return (
    <div className="absolute inset-0 z-40 grid place-items-center bg-black/70 px-6 backdrop-blur-sm">
      <section className="ks-card w-full max-w-lg p-6">
        <h2 className="text-xl font-semibold tracking-tight">{t("voice.add")}</h2>
        <div className="mt-5 grid grid-cols-1 gap-3 sm:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
          <label className="ks-label block">
            {t("voice.name")}
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              className="ks-input mt-2 normal-case tracking-normal"
            />
          </label>
          <label className="ks-label block">
            {t("voice.language")}
            <select
              value={scriptLanguage}
              onChange={(event) =>
                setScriptLanguage(event.target.value as (typeof SCRIPT_LANGUAGES)[number]["id"])
              }
              className="ks-input mt-2 normal-case tracking-normal"
            >
              {SCRIPT_LANGUAGES.map((item) => (
                <option key={item.id} value={item.id}>
                  {t(item.label)}
                </option>
              ))}
            </select>
          </label>
        </div>
        <button
          type="button"
          onClick={() => void chooseFile()}
          className="mt-4 w-full rounded-card border border-dashed border-gold/40 bg-gold/[0.04] px-4 py-8 text-sm normal-case tracking-normal text-parchment/80 transition hover:bg-gold/10"
        >
          {path ? path.split("/").pop() : t("voice.drop")}
        </button>
        <div className="mt-3 rounded-xl border border-white/[0.06] bg-elev/60 px-3 py-3">
          <p className="text-xs font-medium uppercase tracking-[0.14em] text-muted">
            {t("voice.timingTitle")}
          </p>
          <p className="mt-2 text-sm leading-relaxed text-parchment/70">{t("voice.timingBody")}</p>
          <ul className="mt-2 space-y-1 text-xs leading-relaxed text-muted">
            <li>{t("voice.timingIdeal")}</li>
            <li>{t("voice.timingMin")}</li>
            <li>{t("voice.timingTips")}</li>
          </ul>
        </div>
        {quality ? (
          <p className={`mt-3 text-sm ${report?.isValid ? "text-success" : "text-danger"}`}>
            {quality}
          </p>
        ) : null}
        {report?.warnings.map((warning) => (
          <p key={warning} className="mt-1 text-xs text-gold-soft">
            {warning}
          </p>
        ))}
        <label className="ks-label mt-4 block">
          {t("voice.transcript")}
          <textarea
            value={refText}
            onChange={(event) => setRefText(event.target.value)}
            rows={3}
            className="ks-input mt-2 normal-case tracking-normal"
          />
        </label>
        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="px-4 py-2 text-sm text-muted transition hover:text-parchment"
          >
            {t("settings.close")}
          </button>
          <button
            type="button"
            disabled={saving || !report?.isValid || !name.trim() || !refText.trim()}
            onClick={() => void save()}
            className="ks-btn-primary !px-4 !py-2"
          >
            {saving ? t("voice.preparing") : t("voice.save")}
          </button>
        </div>
      </section>
    </div>
  );
}
