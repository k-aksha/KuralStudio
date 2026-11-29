import lockup from "../assets/kural-lockup.png";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function ConsentModal() {
  const settings = useAppStore((state) => state.settings);
  const agree = useAppStore((state) => state.agree);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  return (
    <div className="absolute inset-0 z-40 grid place-items-center bg-ink/95 px-6 backdrop-blur-md">
      <section className="ks-glass w-full max-w-lg px-8 py-10 text-center">
        <img
          src={lockup}
          alt={t("appName")}
          className="mx-auto h-auto w-[220px] object-contain"
          draggable={false}
        />
        <h2 className="mt-8 text-2xl font-semibold tracking-tight">{t("consent.title")}</h2>
        <p className="mt-5 text-[15px] leading-7 text-parchment/75">{t("consent.body")}</p>
        <button type="button" className="ks-btn-primary mt-8" onClick={() => void agree()}>
          {t("consent.agree")}
        </button>
      </section>
    </div>
  );
}
