import { useMemo, useState } from "react";
import {
  cueSkillsCatalog,
  skillDirectiveJson,
  skillsForCategory,
  type CueSkill,
  type CueSkillCategory,
} from "../harness/cueSkills";
import { translate, type Language } from "../i18n";

const CATEGORIES: { id: CueSkillCategory; labelKey: string }[] = [
  { id: "silence", labelKey: "cues.silence" },
  { id: "delivery", labelKey: "cues.delivery" },
  { id: "shape", labelKey: "cues.shape" },
];

export function CueSkillsPanel({ language }: { language: Language }) {
  const t = (path: string, vars?: Record<string, string | number>) =>
    translate(language, path, vars);
  const [selectedId, setSelectedId] = useState(cueSkillsCatalog.skills[0]?.id ?? "beat");
  const [view, setView] = useState<"guide" | "json">("guide");

  const selected = useMemo(
    () => cueSkillsCatalog.skills.find((skill) => skill.id === selectedId) ?? null,
    [selectedId],
  );

  return (
    <div className="mt-6 space-y-5">
      <div className="rounded-2xl border border-white/[0.06] bg-panel px-4 py-3.5">
        <p className="text-sm font-medium text-parchment">{t("settings.skillsTitle")}</p>
        <p className="mt-1 text-xs leading-relaxed text-muted">{t("settings.skillsBody")}</p>
      </div>

      <div className="grid min-h-0 gap-4 lg:grid-cols-[220px_minmax(0,1fr)]">
        <div className="space-y-4">
          {CATEGORIES.map((category) => (
            <div key={category.id}>
              <p className="ks-label mb-2">{t(category.labelKey)}</p>
              <div className="space-y-1">
                {skillsForCategory(category.id).map((skill) => {
                  const active = skill.id === selectedId;
                  return (
                    <button
                      key={skill.id}
                      type="button"
                      onClick={() => setSelectedId(skill.id)}
                      className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-sm transition ${
                        active
                          ? "bg-gold text-ink shadow-glow"
                          : "bg-panel text-parchment/80 hover:bg-elev hover:text-parchment"
                      }`}
                    >
                      <span>{t(skill.labelKey)}</span>
                      <span className={`font-mono text-[10px] ${active ? "text-ink/70" : "text-muted"}`}>
                        [{skill.id}]
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>

        {selected ? (
          <SkillDetail
            skill={selected}
            language={language}
            view={view}
            onViewChange={setView}
          />
        ) : null}
      </div>
    </div>
  );
}

function SkillDetail({
  skill,
  language,
  view,
  onViewChange,
}: {
  skill: CueSkill;
  language: Language;
  view: "guide" | "json";
  onViewChange: (view: "guide" | "json") => void;
}) {
  const t = (path: string, vars?: Record<string, string | number>) =>
    translate(language, path, vars);
  const json = useMemo(() => JSON.stringify(skillDirectiveJson(skill), null, 2), [skill]);

  return (
    <div className="overflow-hidden rounded-2xl border border-white/[0.06] bg-panel">
      <div className="flex items-start justify-between gap-3 border-b border-white/[0.06] px-4 py-3.5">
        <div className="min-w-0">
          <p className="text-base font-semibold tracking-tight">{t(skill.labelKey)}</p>
          <p className="mt-1 text-xs text-muted">
            <span className="font-mono text-gold/90">[{skill.id}]</span>
            <span className="mx-2 text-white/20">·</span>
            {t(`settings.skillsCat.${skill.category}`)}
            {skill.engine.millis != null ? (
              <>
                <span className="mx-2 text-white/20">·</span>
                {skill.engine.millis} ms
              </>
            ) : null}
            {skill.engine.sticky ? (
              <>
                <span className="mx-2 text-white/20">·</span>
                {t("settings.skillsSticky")}
              </>
            ) : null}
          </p>
        </div>
        <div className="inline-flex shrink-0 rounded-xl bg-ink/60 p-1">
          <button
            type="button"
            onClick={() => onViewChange("guide")}
            className={`rounded-lg px-3 py-1.5 text-xs transition ${
              view === "guide" ? "bg-gold text-ink" : "text-parchment/70 hover:text-parchment"
            }`}
          >
            {t("settings.skillsGuide")}
          </button>
          <button
            type="button"
            onClick={() => onViewChange("json")}
            className={`rounded-lg px-3 py-1.5 text-xs transition ${
              view === "json" ? "bg-gold text-ink" : "text-parchment/70 hover:text-parchment"
            }`}
          >
            {t("settings.skillsJson")}
          </button>
        </div>
      </div>

      {view === "guide" ? (
        <div className="space-y-5 px-4 py-4">
          <p className="text-sm leading-relaxed text-parchment/90">{skill.summary}</p>

          <section>
            <p className="ks-label mb-2">{t("settings.skillsEngine")}</p>
            <p className="text-sm leading-relaxed text-muted">
              {skill.category === "silence"
                ? t("settings.skillsEngineSilence", { ms: skill.engine.millis ?? 0 })
                : skill.category === "delivery"
                  ? t("settings.skillsEngineDelivery")
                  : t("settings.skillsEngineShape")}
              {skill.engine.textEffect !== "none" ? (
                <>
                  {" "}
                  <span className="text-parchment/70">
                    ({t("settings.skillsTextEffect")}:{" "}
                    <span className="font-mono text-[12px] text-gold/80">{skill.engine.textEffect}</span>)
                  </span>
                </>
              ) : null}
            </p>
          </section>

          <section>
            <p className="ks-label mb-2">{t("settings.skillsDo")}</p>
            <ul className="space-y-2">
              {skill.model.do.map((item) => (
                <li key={item} className="flex gap-2 text-sm leading-relaxed text-parchment/85">
                  <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-success" />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </section>

          <section>
            <p className="ks-label mb-2">{t("settings.skillsDont")}</p>
            <ul className="space-y-2">
              {skill.model.dont.map((item) => (
                <li key={item} className="flex gap-2 text-sm leading-relaxed text-parchment/85">
                  <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-danger" />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </section>

          <section>
            <p className="ks-label mb-2">{t("settings.skillsProsody")}</p>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {(
                [
                  ["energy", skill.prosody.energy],
                  ["pace", skill.prosody.pace],
                  ["pitch", skill.prosody.pitch],
                  ["volume", skill.prosody.volume],
                  ["contour", skill.prosody.contour],
                  ["emphasis", skill.prosody.emphasis],
                ] as const
              ).map(([key, value]) => (
                <div
                  key={key}
                  className="rounded-xl border border-white/[0.06] bg-ink/40 px-3 py-2"
                >
                  <p className="text-[10px] uppercase tracking-[0.14em] text-muted">{key}</p>
                  <p className="mt-1 font-mono text-xs text-gold/90">{value}</p>
                </div>
              ))}
            </div>
          </section>

          <section>
            <p className="ks-label mb-2">{t("settings.skillsModelLine")}</p>
            <pre className="whitespace-pre-wrap rounded-xl border border-white/[0.06] bg-ink/50 px-3 py-3 font-sans text-[13px] leading-relaxed text-gold/90">
              {skill.model.instruction}
            </pre>
          </section>
        </div>
      ) : (
        <div className="px-4 py-4">
          <p className="mb-3 text-xs leading-relaxed text-muted">{t("settings.skillsJsonHint")}</p>
          <pre className="overflow-x-auto rounded-xl border border-white/[0.06] bg-ink/50 px-3 py-3 font-mono text-[11px] leading-relaxed text-parchment/85">
            {json}
          </pre>
        </div>
      )}
    </div>
  );
}
