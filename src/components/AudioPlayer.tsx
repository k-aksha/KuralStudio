import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { Pause, Play } from "lucide-react";
import WaveSurfer from "wavesurfer.js";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const whole = Math.floor(seconds);
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function AudioPlayer() {
  const settings = useAppStore((state) => state.settings);
  const active = useAppStore((state) => state.activeOutput);
  const exportGeneration = useAppStore((state) => state.exportGeneration);
  const setNotice = useAppStore((state) => state.setNotice);
  const host = useRef<HTMLDivElement>(null);
  const wave = useRef<WaveSurfer | null>(null);
  const [playing, setPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  useEffect(() => {
    if (!host.current || !active || !isTauri()) return;
    setPlaying(false);
    setCurrentTime(0);
    setDuration(active.durationSec || 0);

    const surfer = WaveSurfer.create({
      container: host.current,
      url: convertFileSrc(active.audioPath),
      height: 64,
      waveColor: "rgba(255, 107, 0, 0.35)",
      progressColor: "#FF6B00",
      cursorColor: "#F4F4F5",
      cursorWidth: 2,
      barWidth: 2,
      barGap: 2,
      barRadius: 2,
      interact: true,
      dragToSeek: true,
    });
    wave.current = surfer;

    const onPlay = () => setPlaying(true);
    const onPause = () => setPlaying(false);
    const onReady = () => {
      const total = surfer.getDuration();
      if (Number.isFinite(total) && total > 0) setDuration(total);
    };
    const onTime = () => setCurrentTime(surfer.getCurrentTime());
    const onSeek = () => setCurrentTime(surfer.getCurrentTime());

    surfer.on("play", onPlay);
    surfer.on("pause", onPause);
    surfer.on("finish", onPause);
    surfer.on("ready", onReady);
    surfer.on("timeupdate", onTime);
    surfer.on("interaction", onSeek);
    surfer.on("drag", onSeek);

    return () => {
      surfer.destroy();
      wave.current = null;
    };
  }, [active]);

  if (!active) return <div className="h-24 border-t border-white/[0.06]" />;

  const progress = duration > 0 ? Math.min(1, currentTime / duration) : 0;

  return (
    <div className="border-t border-white/[0.06] bg-surface/80 px-8 py-4 backdrop-blur-md">
      <div className="flex items-center gap-4">
        <button
          type="button"
          aria-label={playing ? t("player.pause") : t("player.play")}
          onClick={() => void wave.current?.playPause()}
          className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-gold text-ink shadow-glow transition hover:bg-gold-soft"
        >
          {playing ? (
            <Pause size={18} fill="currentColor" />
          ) : (
            <Play size={18} fill="currentColor" className="ml-0.5" />
          )}
        </button>

        <div className="min-w-0 flex-1">
          <div
            ref={host}
            className="min-h-[64px] cursor-pointer rounded-card bg-panel/60 px-2 [&_wave]:cursor-pointer"
            title={t("player.seekHint")}
          />
          <label className="mt-2 flex cursor-pointer items-center gap-3">
            <span className="w-10 shrink-0 text-right font-mono text-[11px] tabular-nums text-muted">
              {formatTime(currentTime)}
            </span>
            <input
              type="range"
              min={0}
              max={1}
              step={0.001}
              value={progress}
              aria-label={t("player.timeline")}
              className="player-scrubber h-1.5 w-full cursor-pointer appearance-none bg-transparent"
              style={{
                background: `linear-gradient(to right, #FF6B00 ${progress * 100}%, rgba(255,255,255,0.12) ${progress * 100}%)`,
              }}
              onChange={(event) => {
                const ratio = Number(event.target.value);
                const next = ratio * duration;
                setCurrentTime(next);
                wave.current?.seekTo(ratio);
              }}
            />
            <span className="w-10 shrink-0 font-mono text-[11px] tabular-nums text-muted">
              {formatTime(duration)}
            </span>
          </label>
        </div>

        <button
          type="button"
          className="ks-btn-secondary shrink-0"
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
      </div>
    </div>
  );
}
