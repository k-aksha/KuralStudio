import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  clearVoiceStyleRef,
  isTauri,
  previewValidateAudio,
  toAppError,
  upsertVoiceStyleRef,
} from "../api/tauri";
import { DELIVERY_CUES } from "../harness/cues";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { VoiceProfile } from "../types/ipc";

const STYLE_DELIVERIES = DELIVERY_CUES.filter((tag) => tag !== "normal");

type Props = {
  voice: VoiceProfile;
};

export function StyleTakesPanel({ voice }: Props) {
  const settings = useAppStore((state) => state.settings);
  const refreshVoices = useAppStore((state) => state.refreshVoices);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);

  const [active, setActive] = useState<(typeof STYLE_DELIVERIES)[number] | null>(null);
  const [refText, setRefText] = useState("");
  const [path, setPath] = useState("");
  const [saving, setSaving] = useState(false);

  async function chooseFile(delivery: (typeof STYLE_DELIVERIES)[number]) {
    if (!isTauri()) return;
    const selected = await open({
      multiple: false,
      filters: [{ name: "Audio", extensions: ["wav", "mp3", "m4a", "flac", "ogg"] }],
    });
    if (typeof selected !== "string") return;
    setActive(delivery);
    setPath(selected);
    setRefText(voice.styleRefs[delivery]?.refText ?? voice.refText);
    try {
      await previewValidateAudio(selected);
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  async function save() {
    if (!active || !path) return;
    setSaving(true);
    try {
      await upsertVoiceStyleRef(voice.id, active, path, refText);
      await refreshVoices();
      setActive(null);
      setPath("");
      setRefText("");
    } catch (error) {
      setNotice(toAppError(error).message);
    } finally {
      setSaving(false);
    }
  }

  async function clear(delivery: string) {
    try {
      await clearVoiceStyleRef(voice.id, delivery);
      await refreshVoices();
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  return (
    <div className="mt-3 rounded-card border border-white/[0.08] bg-panel/80 px-3 py-3">
      <p className="text-xs font-medium text-parchment">{t("voice.styleTakes")}</p>
      <p className="mt-1 text-[11px] leading-relaxed text-muted">{t("voice.styleTakesHelp")}</p>
      <ul className="mt-3 space-y-2">
        {STYLE_DELIVERIES.map((delivery) => {
          const take = voice.styleRefs?.[delivery];
          const editing = active === delivery;
          return (
            <li key={delivery} className="rounded-md border border-white/[0.06] px-2 py-2">
              <div className="flex items-center justify-between gap-2">
                <span className="flex items-center gap-2 text-xs text-parchment">
                  <span className={`ks-swatch ks-swatch-${delivery}`} aria-hidden />
                  {t(`cues.${delivery}`)}
                </span>
                <span className="text-[11px] text-muted">
                  {take
                    ? t("voice.styleReady", { seconds: take.durationSec.toFixed(1) })
                    : t("voice.styleMissing")}
                </span>
              </div>
              <div className="mt-2 flex flex-wrap gap-2">
                <button
                  type="button"
                  className="text-[11px] text-gold transition hover:text-parchment"
                  onClick={() => void chooseFile(delivery)}
                >
                  {t("voice.styleAttach")}
                </button>
                {take ? (
                  <button
                    type="button"
                    className="text-[11px] text-muted transition hover:text-danger"
                    onClick={() => void clear(delivery)}
                  >
                    {t("voice.styleClear")}
                  </button>
                ) : null}
              </div>
              {editing ? (
                <div className="mt-2 space-y-2 border-t border-white/[0.06] pt-2">
                  <p className="truncate text-[10px] text-muted">{path}</p>
                  <label className="block text-[11px] text-muted">
                    {t("voice.styleRefText")}
                    <textarea
                      value={refText}
                      onChange={(event) => setRefText(event.target.value)}
                      rows={2}
                      className="mt-1 w-full rounded-md border border-white/10 bg-ink px-2 py-1.5 text-xs text-parchment outline-none focus:border-gold/40"
                    />
                  </label>
                  <button
                    type="button"
                    disabled={saving || !refText.trim()}
                    onClick={() => void save()}
                    className="ks-btn-primary w-full px-2 py-1.5 text-xs disabled:opacity-40"
                  >
                    {saving ? t("voice.preparing") : t("voice.styleSave")}
                  </button>
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
