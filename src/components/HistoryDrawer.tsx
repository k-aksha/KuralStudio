import { save } from "@tauri-apps/plugin-dialog";
import { isTauri, toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";

export function HistoryDrawer() {
  const open = useAppStore((state) => state.historyOpen);
  const settings = useAppStore((state) => state.settings);
  const history = useAppStore((state) => state.history);
  const setActiveOutput = useAppStore((state) => state.setActiveOutput);
  const removeGeneration = useAppStore((state) => state.removeGeneration);
  const exportGeneration = useAppStore((state) => state.exportGeneration);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  return (
    <aside
      className={`shrink-0 overflow-hidden border-l border-white/10 bg-[#15160f] transition-[width] ${open ? "w-[320px]" : "w-0 border-l-0"}`}
      hidden={!open}
    >
      <div className="flex h-full w-[320px] flex-col">
        <h2 className="border-b border-white/10 px-5 py-5 text-lg">{t("history.title")}</h2>
        <div className="flex-1 overflow-y-auto px-4 py-3">
          {history.length === 0 ? <p className="text-sm text-parchment/50">{t("history.empty")}</p> : null}
          <ul className="space-y-3">
            {history.map((item) => (
              <li key={item.id} className="border border-white/10 p-3">
                <p className="line-clamp-2 text-sm">{item.inputText}</p>
                <p className="mt-1 text-xs text-parchment/45">{item.createdAt}</p>
                <div className="mt-3 flex gap-3 text-xs">
                  <button type="button" onClick={() => setActiveOutput(item)}>
                    {t("history.replay")}
                  </button>
                  <button
                    type="button"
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
                    onClick={() => {
                      void removeGeneration(item.id).catch((error: unknown) => setNotice(toAppError(error).message));
                    }}
                  >
                    {t("history.delete")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </aside>
  );
}
