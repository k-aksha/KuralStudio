import { X } from "lucide-react";
import { cueLabelKey, SILENCE_GLYPH, type CuePayload } from "../harness/cues";
import type { SilenceKind } from "../harness/parse";
import { translate, type Language } from "../i18n";

const toneClass: Record<CuePayload["type"], string> = {
  silence: "border-gold/40 bg-gold/15 text-gold",
  delivery: "border-white/15 bg-elev text-parchment/85",
  shape: "border-white/12 bg-white/[0.06] text-parchment/75",
};

type Props = {
  cueType: CuePayload["type"];
  tag: string;
  language: Language;
  removable?: boolean;
  onRemove?: () => void;
  className?: string;
};

export function CueChip({
  cueType,
  tag,
  language,
  removable = false,
  onRemove,
  className = "",
}: Props) {
  const label = translate(language, cueLabelKey(tag));
  return (
    <span
      className={`inline-flex max-w-full items-center gap-1 rounded-pill border px-2.5 py-1 text-[11px] font-medium ${toneClass[cueType]} ${className}`}
    >
      {cueType === "silence" ? (
        <span
          className="ks-chip-glyph"
          aria-hidden
          dangerouslySetInnerHTML={{ __html: SILENCE_GLYPH[tag as SilenceKind] }}
        />
      ) : null}
      <span className="truncate">{label}</span>
      {removable ? (
        <button
          type="button"
          aria-label={translate(language, "timeline.remove")}
          onClick={(event) => {
            event.stopPropagation();
            onRemove?.();
          }}
          className="rounded-full p-0.5 opacity-70 transition hover:opacity-100"
        >
          <X size={12} />
        </button>
      ) : null}
    </span>
  );
}
