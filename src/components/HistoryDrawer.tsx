import { X } from "lucide-react";
import { save } from "@tauri-apps/plugin-dialog";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function HistoryDrawer() {
  const open = useAppStore((state) => state.historyOpen);
  const setOpen = useAppStore((state) => state.setHistoryOpen);
  const settings = useAppStore((state) => state.settings);
  const history = useAppStore((state) => state.history);
  const setActiveOutput = useAppStore((state) => state.setActiveOutput);
  const removeGeneration = useAppStore((state) => state.removeGeneration);
  const exportGeneration = useAppStore((state) => state.exportGeneration);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  if (!open) return null;

  return (
    <div className="absolute inset-0 z-30 flex justify-end bg-black/50 backdrop-blur-sm">
      <button
        type="button"
        aria-label={t("settings.close")}
        className="flex-1"
        onClick={() => setOpen(false)}
      />
      <aside className="flex h-full w-[320px] flex-col border-l border-white/[0.06] bg-surface shadow-card">
        <div className="flex items-center justify-between border-b border-white/[0.06] px-5 py-5">
          <h2 className="text-lg font-semibold tracking-tight">{t("history.title")}</h2>
          <button type="button" onClick={() => setOpen(false)} className="ks-icon-btn !p-2">
            <X size={16} />
          </button>
        </div>
        <div className="flex-1 overflow-y-auto px-4 py-3">
          {history.length === 0 ? <p className="text-sm text-muted">{t("history.empty")}</p> : null}
          <ul className="space-y-3">
            {history.map((item) => (
              <li key={item.id} className="ks-card p-3">
                <p className="line-clamp-2 text-sm">{item.inputText}</p>
                <p className="mt-1 text-xs text-muted">{item.createdAt}</p>
                <div className="mt-3 flex gap-3 text-xs">
                  <button
                    type="button"
                    className="text-gold transition hover:text-gold-soft"
                    onClick={() => {
                      setActiveOutput(item);
                      setOpen(false);
                    }}
                  >
                    {t("history.replay")}
                  </button>
                  <button
                    type="button"
                    className="text-muted transition hover:text-parchment"
                    onClick={() => {
                      void (async () => {
                        if (!isTauri()) return;
                        const dest = await save({ defaultPath: "kuralstudio.wav" });
                        if (typeof dest !== "string") return;
                        try {
                          await exportGeneration(item.id, dest);
                        } catch (error) {
                          setNotice(toAppError(error).message);
                        }
                      })();
                    }}
                  >
                    {t("history.export")}
                  </button>
                  <button
                    type="button"
                    className="text-muted transition hover:text-danger"
                    onClick={() => {
                      void removeGeneration(item.id).catch((error: unknown) =>
                        setNotice(toAppError(error).message),
                      );
                    }}
                  >
                    {t("history.delete")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </div>
      </aside>
    </div>
  );
}
