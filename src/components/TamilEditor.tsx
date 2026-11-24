import { estimateChunks, translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function TamilEditor() {
  const settings = useAppStore((state) => state.settings);
  const draft = useAppStore((state) => state.draft);
  const setDraft = useAppStore((state) => state.setDraft);
  const saveSettings = useAppStore((state) => state.saveSettings);
  const speak = useAppStore((state) => state.speak);
  const stopSpeech = useAppStore((state) => state.stopSpeech);
  const busy = useAppStore((state) => state.busy);
  const selectedVoiceId = useAppStore((state) => state.selectedVoiceId);
  const generation = useAppStore((state) => state.generation);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string, vars?: Record<string, string | number>) => translate(language, path, vars);
  const speaking = busy === "speech";
  const chunks = estimateChunks(draft);
  const characters = [...draft].length;

  return (
    <section className="flex min-h-0 flex-1 flex-col px-8 py-6">
      <div className="mb-3 flex items-center justify-between text-xs uppercase tracking-[0.16em] text-parchment/45">
        <span>{t("editor.characters", { count: characters })}</span>
        <span>{t("editor.chunks", { count: chunks })}</span>
      </div>
      <textarea
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        placeholder={t("editor.placeholder")}
        className="min-h-0 flex-1 resize-none bg-transparent text-2xl leading-relaxed text-parchment outline-none placeholder:text-parchment/25"
      />
      <div className="mt-4 flex flex-wrap items-center gap-4">
        <label className="flex items-center gap-2 text-sm text-parchment/75">
          <input
            type="checkbox"
            checked={settings?.normalizeNumbers ?? true}
            onChange={(event) => void saveSettings({ normalizeNumbers: event.target.checked })}
          />
          {t("editor.normalizeNumbers")}
        </label>
        {speaking ? (
          <button type="button" onClick={() => void stopSpeech()} className="bg-parchment px-5 py-3 text-sm text-ink">
            {t("editor.cancel")}
          </button>
        ) : (
          <button
            type="button"
            disabled={!selectedVoiceId || draft.trim().length === 0}
            onClick={() => void speak()}
            className="bg-gold px-5 py-3 text-sm font-medium text-ink disabled:opacity-40"
          >
            {t("editor.generate")}
          </button>
        )}
        {speaking && generation ? (
          <div className="min-w-[180px] flex-1">
            <div className="h-1 bg-white/10">
              <div className="h-full bg-gold" style={{ width: `${generation.percent}%` }} />
            </div>
            <p className="mt-1 text-xs text-parchment/50">
              {generation.currentChunk}/{generation.totalChunks}
            </p>
          </div>
        ) : null}
      </div>
    </section>
  );
}
