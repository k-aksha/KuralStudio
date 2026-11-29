import {
  DELIVERY_CUES,
  SHAPE_CUES,
  SILENCE_CUES,
  writeCuePayload,
  type CuePayload,
} from "../harness/cues";
import { translate, type Language } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import { CueChip } from "./CueChip";

function PaletteChip({
  payload,
  language,
  onInsert,
}: {
  payload: CuePayload;
  language: Language;
  onInsert: (payload: CuePayload) => void;
}) {
  return (
    <button
      type="button"
      draggable
      onDragStart={(event) => writeCuePayload(event, payload)}
      onClick={() => onInsert(payload)}
      className="cursor-grab active:cursor-grabbing"
      title={translate(language, "cues.dragHint")}
    >
      <CueChip cueType={payload.type} tag={payload.tag} language={language} />
    </button>
  );
}

export function CuePalette() {
  const settings = useAppStore((state) => state.settings);
  const insertCue = useAppStore((state) => state.insertCue);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  return (
    <aside className="flex w-[280px] shrink-0 flex-col border-l border-white/[0.06] bg-surface">
      <div className="border-b border-white/[0.06] px-5 py-5">
        <p className="ks-label text-gold">{t("cues.panelTitle")}</p>
        <p className="mt-2 text-sm leading-relaxed text-muted">{t("cues.dragHint")}</p>
      </div>
      <div className="flex-1 space-y-6 overflow-y-auto px-4 py-4">
        <section>
          <p className="ks-label mb-3">{t("cues.silence")}</p>
          <div className="flex flex-wrap gap-2">
            {SILENCE_CUES.map((tag) => (
              <PaletteChip
                key={tag}
                payload={{ type: "silence", tag }}
                language={language}
                onInsert={insertCue}
              />
            ))}
          </div>
        </section>
        <section>
          <p className="ks-label mb-3">{t("cues.delivery")}</p>
          <div className="flex flex-wrap gap-2">
            {DELIVERY_CUES.map((tag) => (
              <PaletteChip
                key={tag}
                payload={{ type: "delivery", tag }}
                language={language}
                onInsert={insertCue}
              />
            ))}
          </div>
        </section>
        <section>
          <p className="ks-label mb-3">{t("cues.shape")}</p>
          <div className="flex flex-wrap gap-2">
            {SHAPE_CUES.map((tag) => (
              <PaletteChip
                key={tag}
                payload={{ type: "shape", tag }}
                language={language}
                onInsert={insertCue}
              />
            ))}
          </div>
        </section>
        <p className="text-xs leading-relaxed text-muted">{t("cues.hint")}</p>
      </div>
    </aside>
  );
}
