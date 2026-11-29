import { useState, type ReactNode } from "react";
import {
  ArrowLeft,
  Cpu,
  Globe2,
  KeyRound,
  Mic2,
  Sparkles,
  Type,
  Wand2,
} from "lucide-react";
import { toAppError } from "../api/tauri";
import { translate } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import type { AppSettings, TtsProvider } from "../types/ipc";
import { expressionSupportForProvider } from "../harness/cueSkills";
import { CueSkillsPanel } from "./CueSkillsPanel";

type CategoryId = "speech" | "local" | "script" | "skills" | "language";

const idleChoices = [
  { minutes: 5, label: "settings.idle5" },
  { minutes: 10, label: "settings.idle10" },
  { minutes: 30, label: "settings.idle30" },
  { minutes: 0, label: "settings.idleNever" },
] as const;

const providers: { id: TtsProvider; label: string }[] = [
  { id: "local", label: "settings.providerLocal" },
  { id: "openai", label: "settings.providerOpenai" },
  { id: "gemini", label: "settings.providerGemini" },
  { id: "ollama", label: "settings.providerOllama" },
];

const openaiVoices = [
  "alloy",
  "ash",
  "ballad",
  "coral",
  "echo",
  "fable",
  "nova",
  "onyx",
  "sage",
  "shimmer",
];
const geminiVoices = ["Kore", "Aoede", "Charon", "Fenrir", "Puck", "Leda", "Orus", "Zephyr"];

const categories: {
  id: CategoryId;
  label: string;
  icon: ReactNode;
}[] = [
  { id: "speech", label: "settings.navSpeech", icon: <Mic2 size={16} /> },
  { id: "local", label: "settings.navLocal", icon: <Cpu size={16} /> },
  { id: "script", label: "settings.navScript", icon: <Type size={16} /> },
  { id: "skills", label: "settings.navSkills", icon: <Wand2 size={16} /> },
  { id: "language", label: "settings.navLanguage", icon: <Globe2 size={16} /> },
];

function SettingsGroup({ children }: { children: ReactNode }) {
  return (
    <div className="overflow-hidden rounded-2xl border border-white/[0.06] bg-panel divide-y divide-white/[0.06]">
      {children}
    </div>
  );
}

function SettingsRow({
  title,
  subtitle,
  trailing,
  children,
}: {
  title: string;
  subtitle?: string;
  trailing?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="px-4 py-3.5">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="text-sm font-medium text-parchment">{title}</p>
          {subtitle ? <p className="mt-1 text-xs leading-relaxed text-muted">{subtitle}</p> : null}
        </div>
        {trailing ? <div className="shrink-0">{trailing}</div> : null}
      </div>
      {children ? <div className="mt-3">{children}</div> : null}
    </div>
  );
}

function Segmented<T extends string | number>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="inline-flex flex-wrap gap-1 rounded-xl bg-ink/60 p-1">
      {options.map((option) => (
        <button
          key={String(option.value)}
          type="button"
          onClick={() => onChange(option.value)}
          className={`rounded-lg px-3 py-1.5 text-sm transition ${
            value === option.value
              ? "bg-gold text-ink shadow-glow"
              : "text-parchment/70 hover:text-parchment"
          }`}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

function Toggle({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`relative h-7 w-12 rounded-full transition ${
        checked ? "bg-gold" : "bg-white/15"
      }`}
    >
      <span
        className={`absolute top-0.5 h-6 w-6 rounded-full bg-white shadow transition ${
          checked ? "left-[22px]" : "left-0.5"
        }`}
      />
    </button>
  );
}

export function SettingsPage() {
  const open = useAppStore((state) => state.settingsOpen);
  const settings = useAppStore((state) => state.settings);
  const secrets = useAppStore((state) => state.secrets);
  const setOpen = useAppStore((state) => state.setSettingsOpen);
  const saveSettings = useAppStore((state) => state.saveSettings);
  const saveToken = useAppStore((state) => state.saveToken);
  const clearToken = useAppStore((state) => state.clearToken);
  const saveOpenai = useAppStore((state) => state.saveOpenai);
  const clearOpenai = useAppStore((state) => state.clearOpenai);
  const saveGemini = useAppStore((state) => state.saveGemini);
  const clearGemini = useAppStore((state) => state.clearGemini);
  const unload = useAppStore((state) => state.unload);
  const setModelSetupOpen = useAppStore((state) => state.setModelSetupOpen);
  const setNotice = useAppStore((state) => state.setNotice);
  const [category, setCategory] = useState<CategoryId>("speech");
  const [query, setQuery] = useState("");
  const [token, setToken] = useState("");
  const [openaiKey, setOpenaiKey] = useState("");
  const [geminiKey, setGeminiKey] = useState("");

  if (!open || !settings) return null;

  const language = settings.uiLanguage;
  const t = (path: string) => translate(language, path);
  const provider = settings.ttsProvider ?? "local";

  const q = query.trim().toLowerCase();
  const filteredCategories = !q
    ? categories
    : categories.filter((item) => t(item.label).toLowerCase().includes(q));

  async function patch(next: Partial<AppSettings>) {
    try {
      await saveSettings(next);
    } catch (error) {
      setNotice(toAppError(error).message);
    }
  }

  const title =
    category === "speech"
      ? t("settings.navSpeech")
      : category === "local"
        ? t("settings.navLocal")
        : category === "script"
          ? t("settings.navScript")
          : category === "skills"
            ? t("settings.navSkills")
            : t("settings.navLanguage");

  return (
    <div className="absolute inset-0 z-40 flex flex-col bg-ink text-parchment">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-white/[0.06] bg-surface/90 px-5 backdrop-blur-md">
        <button
          type="button"
          onClick={() => setOpen(false)}
          className="ks-icon-btn inline-flex items-center gap-2 !px-3"
        >
          <ArrowLeft size={16} />
          <span className="text-sm">{t("settings.done")}</span>
        </button>
        <h1 className="text-base font-semibold tracking-tight">{t("settings.title")}</h1>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="flex w-[260px] shrink-0 flex-col border-r border-white/[0.06] bg-surface">
          <div className="p-3">
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder={t("settings.search")}
              className="ks-input !rounded-xl !py-2.5"
            />
          </div>
          <nav className="flex-1 space-y-1 overflow-y-auto px-2 pb-4">
            {filteredCategories.map((item) => {
              const active = category === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setCategory(item.id)}
                  className={`flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left text-sm transition ${
                    active
                      ? "bg-gold/15 text-gold"
                      : "text-parchment/75 hover:bg-white/[0.04] hover:text-parchment"
                  }`}
                >
                  <span
                    className={`flex h-7 w-7 items-center justify-center rounded-lg ${
                      active ? "bg-gold text-ink" : "bg-elev text-parchment/70"
                    }`}
                  >
                    {item.icon}
                  </span>
                  {t(item.label)}
                </button>
              );
            })}
          </nav>
        </aside>

        <section className="min-w-0 flex-1 overflow-y-auto px-8 py-8">
          <div className="mx-auto w-full max-w-2xl">
            <h2 className="text-2xl font-semibold tracking-tight">{title}</h2>

            {category === "speech" ? (
              <div className="mt-6 space-y-5">
                <p className="text-sm leading-relaxed text-muted">{t("settings.providerHint")}</p>
                <SettingsGroup>
                  <SettingsRow title={t("settings.provider")}>
                    <Segmented
                      value={provider}
                      onChange={(value) => void patch({ ttsProvider: value })}
                      options={providers.map((item) => ({
                        value: item.id,
                        label: t(item.label),
                      }))}
                    />
                  </SettingsRow>
                  <SettingsRow
                    title={t("settings.expressionSupport")}
                    subtitle={t(
                      `settings.expression.${expressionSupportForProvider(provider)}`,
                    )}
                  />
                </SettingsGroup>

                {provider === "openai" ? (
                  <SettingsGroup>
                    <SettingsRow
                      title={t("settings.openai")}
                      subtitle={
                        secrets.hasOpenaiKey ? t("settings.keySaved") : t("settings.keyMissing")
                      }
                      trailing={<KeyRound size={16} className="text-muted" />}
                    >
                      <input
                        type="password"
                        value={openaiKey}
                        onChange={(event) => setOpenaiKey(event.target.value)}
                        placeholder={t("settings.openaiKey")}
                        className="ks-input"
                      />
                      <div className="mt-3 flex flex-wrap gap-2">
                        <button
                          type="button"
                          className="ks-btn-ghost"
                          onClick={() => {
                            void saveOpenai(openaiKey)
                              .then(() => {
                                setOpenaiKey("");
                                setNotice(t("settings.keyUpdated"), "ok");
                              })
                              .catch((error: unknown) => setNotice(toAppError(error).message));
                          }}
                        >
                          {t("settings.updateToken")}
                        </button>
                        <button
                          type="button"
                          className="ks-btn-ghost"
                          onClick={() =>
                            void clearOpenai().catch((error: unknown) =>
                              setNotice(toAppError(error).message),
                            )
                          }
                        >
                          {t("settings.clearToken")}
                        </button>
                      </div>
                    </SettingsRow>
                    <SettingsRow title={t("settings.voice")}>
                      <select
                        value={settings.openaiVoice}
                        onChange={(event) => void patch({ openaiVoice: event.target.value })}
                        className="ks-input"
                      >
                        {openaiVoices.map((voice) => (
                          <option key={voice} value={voice}>
                            {voice}
                          </option>
                        ))}
                      </select>
                    </SettingsRow>
                  </SettingsGroup>
                ) : null}

                {provider === "gemini" ? (
                  <SettingsGroup>
                    <SettingsRow
                      title={t("settings.gemini")}
                      subtitle={
                        secrets.hasGeminiKey ? t("settings.keySaved") : t("settings.keyMissing")
                      }
                      trailing={<KeyRound size={16} className="text-muted" />}
                    >
                      <input
                        type="password"
                        value={geminiKey}
                        onChange={(event) => setGeminiKey(event.target.value)}
                        placeholder={t("settings.geminiKey")}
                        className="ks-input"
                      />
                      <div className="mt-3 flex flex-wrap gap-2">
                        <button
                          type="button"
                          className="ks-btn-ghost"
                          onClick={() => {
                            void saveGemini(geminiKey)
                              .then(() => {
                                setGeminiKey("");
                                setNotice(t("settings.keyUpdated"), "ok");
                              })
                              .catch((error: unknown) => setNotice(toAppError(error).message));
                          }}
                        >
                          {t("settings.updateToken")}
                        </button>
                        <button
                          type="button"
                          className="ks-btn-ghost"
                          onClick={() =>
                            void clearGemini().catch((error: unknown) =>
                              setNotice(toAppError(error).message),
                            )
                          }
                        >
                          {t("settings.clearToken")}
                        </button>
                      </div>
                    </SettingsRow>
                    <SettingsRow title={t("settings.voice")}>
                      <select
                        value={settings.geminiVoice}
                        onChange={(event) => void patch({ geminiVoice: event.target.value })}
                        className="ks-input"
                      >
                        {geminiVoices.map((voice) => (
                          <option key={voice} value={voice}>
                            {voice}
                          </option>
                        ))}
                      </select>
                    </SettingsRow>
                  </SettingsGroup>
                ) : null}

                {provider === "ollama" ? (
                  <SettingsGroup>
                    <SettingsRow title={t("settings.ollama")} subtitle={t("settings.ollamaHint")}>
                      <label className="ks-label block">{t("settings.ollamaHost")}</label>
                      <input
                        value={settings.ollamaHost}
                        onChange={(event) => void patch({ ollamaHost: event.target.value })}
                        className="ks-input mt-2"
                      />
                      <label className="ks-label mt-4 block">{t("settings.ollamaModel")}</label>
                      <input
                        value={settings.ollamaModel}
                        onChange={(event) => void patch({ ollamaModel: event.target.value })}
                        className="ks-input mt-2"
                      />
                      <label className="ks-label mt-4 block">{t("settings.voice")}</label>
                      <input
                        value={settings.ollamaVoice}
                        onChange={(event) => void patch({ ollamaVoice: event.target.value })}
                        className="ks-input mt-2"
                      />
                    </SettingsRow>
                  </SettingsGroup>
                ) : null}
              </div>
            ) : null}

            {category === "local" ? (
              <div className="mt-6 space-y-5">
                <SettingsGroup>
                  <SettingsRow title={t("settings.compute")}>
                    <Segmented
                      value={settings.computeDevice === "cpu" ? "cpu" : "auto"}
                      onChange={(value) => void patch({ computeDevice: value })}
                      options={[
                        { value: "auto" as const, label: t("settings.auto") },
                        { value: "cpu" as const, label: t("settings.cpu") },
                      ]}
                    />
                  </SettingsRow>
                  <SettingsRow title={t("settings.idle")}>
                    <Segmented
                      value={settings.idleUnloadMinutes}
                      onChange={(value) => void patch({ idleUnloadMinutes: value })}
                      options={idleChoices.map((choice) => ({
                        value: choice.minutes,
                        label: t(choice.label),
                      }))}
                    />
                    <button
                      type="button"
                      className="ks-btn-ghost mt-3"
                      onClick={() =>
                        void unload().catch((error: unknown) =>
                          setNotice(toAppError(error).message),
                        )
                      }
                    >
                      {t("settings.unloadNow")}
                    </button>
                  </SettingsRow>
                </SettingsGroup>

                <SettingsGroup>
                  <SettingsRow title={t("settings.token")} subtitle={t("settings.tokenHelp")}>
                    <input
                      type="password"
                      value={token}
                      onChange={(event) => setToken(event.target.value)}
                      className="ks-input"
                    />
                    <div className="mt-3 flex flex-wrap gap-2">
                      <button
                        type="button"
                        className="ks-btn-ghost"
                        onClick={() => {
                          void saveToken(token)
                            .then(() => setToken(""))
                            .catch((error: unknown) => setNotice(toAppError(error).message));
                        }}
                      >
                        {t("settings.updateToken")}
                      </button>
                      <button
                        type="button"
                        className="ks-btn-ghost"
                        onClick={() =>
                          void clearToken().catch((error: unknown) =>
                            setNotice(toAppError(error).message),
                          )
                        }
                      >
                        {t("settings.clearToken")}
                      </button>
                    </div>
                  </SettingsRow>
                  <SettingsRow
                    title={t("model.title")}
                    subtitle={t("settings.modelHelp")}
                    trailing={<Sparkles size={16} className="text-gold" />}
                  >
                    <button
                      type="button"
                      className="ks-btn-secondary"
                      onClick={() => {
                        setOpen(false);
                        setModelSetupOpen(true);
                      }}
                    >
                      {t("settings.openModelSetup")}
                    </button>
                  </SettingsRow>
                </SettingsGroup>
              </div>
            ) : null}

            {category === "script" ? (
              <div className="mt-6 space-y-5">
                <SettingsGroup>
                  <SettingsRow
                    title={t("editor.normalizeNumbers")}
                    subtitle={t("settings.normalizeHelp")}
                    trailing={
                      <Toggle
                        checked={settings.normalizeNumbers ?? true}
                        onChange={(checked) => void patch({ normalizeNumbers: checked })}
                      />
                    }
                  />
                  <SettingsRow
                    title={t("editor.tanglishAssist")}
                    subtitle={t("settings.tanglishHelp")}
                    trailing={
                      <Toggle
                        checked={settings.tanglishAssist ?? true}
                        onChange={(checked) => void patch({ tanglishAssist: checked })}
                      />
                    }
                  />
                </SettingsGroup>
              </div>
            ) : null}

            {category === "skills" ? <CueSkillsPanel language={language} /> : null}

            {category === "language" ? (
              <div className="mt-6 space-y-5">
                <SettingsGroup>
                  <SettingsRow title={t("settings.language")}>
                    <Segmented
                      value={language}
                      onChange={(value) => void patch({ uiLanguage: value })}
                      options={[
                        { value: "en" as const, label: t("settings.english") },
                        { value: "ta" as const, label: t("settings.tamil") },
                        { value: "hi" as const, label: t("settings.hindi") },
                        { value: "kn" as const, label: t("settings.kannada") },
                        { value: "ml" as const, label: t("settings.malayalam") },
                        { value: "te" as const, label: t("settings.telugu") },
                      ]}
                    />
                  </SettingsRow>
                </SettingsGroup>
              </div>
            ) : null}
          </div>
        </section>
      </div>
    </div>
  );
}
