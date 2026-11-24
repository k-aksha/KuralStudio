import { useAppStore } from "../store/useAppStore";
import { translate } from "../i18n";

export function ConsentModal() {
  const settings = useAppStore((state) => state.settings);
  const agree = useAppStore((state) => state.agree);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  return (
    <div className="absolute inset-0 z-40 grid place-items-center bg-ink/90 px-6 backdrop-blur-sm">
      <section className="w-full max-w-lg border border-gold/40 bg-[#171812] px-8 py-10 shadow-2xl">
        <p className="text-[11px] uppercase tracking-[0.32em] text-gold">{t("appName")}</p>
        <h2 className="mt-4 text-3xl font-medium tracking-tight">{t("consent.title")}</h2>
        <p className="mt-5 text-[15px] leading-7 text-parchment/80">{t("consent.body")}</p>
        <button
          type="button"
          className="mt-8 bg-gold px-5 py-3 text-sm font-medium text-ink"
          onClick={() => void agree()}
        >
          {t("consent.agree")}
        </button>
      </section>
    </div>
  );
}
