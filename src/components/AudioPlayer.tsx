import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import WaveSurfer from "wavesurfer.js";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function AudioPlayer() {
  const settings = useAppStore((state) => state.settings);
  const active = useAppStore((state) => state.activeOutput);
  const exportGeneration = useAppStore((state) => state.exportGeneration);
  const setNotice = useAppStore((state) => state.setNotice);
  const host = useRef<HTMLDivElement>(null);
  const wave = useRef<WaveSurfer | null>(null);
  const [playing, setPlaying] = useState(false);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  useEffect(() => {
    if (!host.current || !active || !isTauri()) return;
    const surfer = WaveSurfer.create({
      container: host.current,
      url: convertFileSrc(active.audioPath),
      height: 72,
      waveColor: "#d6a15c",
      progressColor: "#f4f0e6",
      cursorColor: "#f4f0e6",
      barWidth: 2,
      barGap: 2,
    });
    wave.current = surfer;
    const onPlay = () => setPlaying(true);
    const onPause = () => setPlaying(false);
    surfer.on("play", onPlay);
    surfer.on("pause", onPause);
    surfer.on("finish", onPause);
    return () => {
      surfer.destroy();
      wave.current = null;
    };
  }, [active]);

  if (!active) return <div className="h-24 border-t border-white/10" />;

  return (
    <div className="border-t border-white/10 px-8 py-4">
      <div ref={host} className="min-h-[72px]" />
      <div className="mt-3 flex items-center gap-3">
        <button
          type="button"
          onClick={() => void wave.current?.playPause()}
          className="border border-white/15 px-4 py-2 text-sm"
        >
          {playing ? t("editor.cancel") : t("history.replay")}
        </button>
        <button
          type="button"
          className="border border-gold/50 px-4 py-2 text-sm text-gold"
          onClick={() => {
            void (async () => {
              if (!isTauri()) return;
              const dest = await save({
                defaultPath: "kuralstudio.wav",
                filters: [
                  { name: "WAV", extensions: ["wav"] },
                  { name: "MP3", extensions: ["mp3"] },
                ],
              });
              if (typeof dest !== "string") return;
              try {
                await exportGeneration(active.id, dest);
              } catch (error) {
                setNotice(toAppError(error).message);
              }
            })();
          }}
        >
          {t("editor.exportWav")}
        </button>
        <span className="text-xs text-parchment/45">{active.durationSec.toFixed(1)}s</span>
      </div>
    </div>
  );
}
