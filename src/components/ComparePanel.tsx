import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Pause, Play, Pin } from "lucide-react";
import WaveSurfer from "wavesurfer.js";
import { isTauri } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { GenerationRecord } from "../types/ipc";

function MiniPlayer({
  label,
  record,
  active,
  onSelect,
  onPin,
  pinLabel,
}: {
  label: string;
  record: GenerationRecord;
  active: boolean;
  onSelect: () => void;
  onPin: () => void;
  pinLabel: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  const wave = useRef<WaveSurfer | null>(null);
  const [playing, setPlaying] = useState(false);

  useEffect(() => {
    if (!host.current || !isTauri()) return;
    const surfer = WaveSurfer.create({
      container: host.current,
      url: convertFileSrc(record.audioPath),
      height: 36,
      waveColor: "rgba(255, 107, 0, 0.28)",
      progressColor: "#FF6B00",
      cursorWidth: 1,
      barWidth: 2,
      barGap: 1,
      interact: true,
      dragToSeek: true,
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
  }, [record.id, record.audioPath]);

  return (
    <div
      className={`rounded-card border px-3 py-3 transition ${
        active ? "border-gold/50 bg-gold/10 shadow-glow" : "border-white/[0.06] bg-panel"
      }`}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={onSelect}
          className="flex items-center gap-2 text-xs font-medium uppercase tracking-[0.14em] text-muted"
        >
          {label}
          {active ? <span className="ks-pill-ok">live</span> : null}
        </button>
        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label={playing ? "Pause" : "Play"}
            onClick={() => void wave.current?.playPause()}
            className="ks-icon-btn !p-1.5 text-gold"
          >
            {playing ? <Pause size={14} /> : <Play size={14} />}
          </button>
          <button
            type="button"
            onClick={onPin}
            className="ks-btn-ghost inline-flex items-center gap-1 !px-2 !py-1 text-[11px]"
          >
            <Pin size={12} />
            {pinLabel}
          </button>
        </div>
      </div>
      <div ref={host} className="min-h-[36px]" />
      <p className="mt-1 truncate text-[11px] text-muted">
        {record.durationSec.toFixed(1)}s · {record.normalizedText || record.inputText}
      </p>
    </div>
  );
}

export function ComparePanel() {
  const settings = useAppStore((state) => state.settings);
  const slotA = useAppStore((state) => state.compareA);
  const slotB = useAppStore((state) => state.compareB);
  const active = useAppStore((state) => state.activeOutput);
  const pinCompare = useAppStore((state) => state.pinCompare);
  const setActiveOutput = useAppStore((state) => state.setActiveOutput);
  const clearCompare = useAppStore((state) => state.clearCompare);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  if (!slotA && !slotB) return null;

  return (
    <div className="border-t border-white/[0.06] px-8 py-3">
      <div className="mb-2 flex items-center justify-between">
        <p className="ks-label">{t("compare.title")}</p>
        <button
          type="button"
          onClick={clearCompare}
          className="text-[11px] text-muted transition hover:text-parchment"
        >
          {t("compare.clear")}
        </button>
      </div>
      <div className="grid gap-3 md:grid-cols-2">
        {slotA ? (
          <MiniPlayer
            label={t("compare.a")}
            record={slotA}
            active={active?.id === slotA.id}
            onSelect={() => setActiveOutput(slotA)}
            onPin={() => pinCompare("a")}
            pinLabel={t("compare.pin")}
          />
        ) : (
          <div className="rounded-card border border-dashed border-white/10 px-3 py-6 text-center text-xs text-muted">
            {t("compare.emptyA")}
          </div>
        )}
        {slotB ? (
          <MiniPlayer
            label={t("compare.b")}
            record={slotB}
            active={active?.id === slotB.id}
            onSelect={() => setActiveOutput(slotB)}
            onPin={() => pinCompare("b")}
            pinLabel={t("compare.pin")}
          />
        ) : (
          <div className="rounded-card border border-dashed border-white/10 px-3 py-6 text-center text-xs text-muted">
            {t("compare.emptyB")}
          </div>
        )}
      </div>
    </div>
  );
}
