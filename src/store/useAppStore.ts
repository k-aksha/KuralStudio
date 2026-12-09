import { create } from "zustand";
import {
  acceptConsent,
  cancelGeneration,
  cancelModelDownload,
  clearGeminiKey,
  clearHfToken,
  clearOpenaiKey,
  deleteGeneration,
  deleteVoiceProfile,
  downloadDictationModel,
  downloadIndicf5Model,
  exportAudio,
  generateSpeech,
  getDictationStatus,
  getModelStatus,
  getProviderSecrets,
  getSettings,
  isTauri,
  listGenerations,
  listVoiceProfiles,
  saveGeminiKey,
  saveHfToken,
  saveOpenaiKey,
  toAppError,
  unloadModelNow,
  updateSettings,
} from "../api/tauri";
import type { CuePayload } from "../harness/cues";
import type {
  AppSettings,
  DictationStatus,
  DownloadProgressEvent,
  GenerationProgressEvent,
  GenerationRecord,
  ModelStatus,
  ProviderSecrets,
  VoiceProfile,
} from "../types/ipc";

export const fallbackSettings: AppSettings = {
  consentAccepted: false,
  computeDevice: "auto",
  idleUnloadMinutes: 10,
  uiLanguage: "en",
  normalizeNumbers: true,
  tanglishAssist: true,
  ttsProvider: "local",
  openaiVoice: "nova",
  geminiVoice: "Kore",
  ollamaHost: "http://127.0.0.1:11434",
  ollamaModel: "phonon",
  ollamaVoice: "Zoey",
  activeModelPath: null,
};

export const fallbackSecrets: ProviderSecrets = {
  hasHfToken: false,
  hasOpenaiKey: false,
  hasGeminiKey: false,
};

type StudioState = {
  settings: AppSettings | null;
  secrets: ProviderSecrets;
  model: ModelStatus | null;
  voices: VoiceProfile[];
  history: GenerationRecord[];
  selectedVoiceId: string | null;
  activeOutput: GenerationRecord | null;
  compareA: GenerationRecord | null;
  compareB: GenerationRecord | null;
  draft: string;
  cueInsertAt: number | null;
  pendingCue: CuePayload | null;
  /** Text waiting to be inserted at the editor caret (dictation). */
  pendingInsert: string | null;
  dictation: DictationStatus | null;
  dictationDownload: DownloadProgressEvent | null;
  download: DownloadProgressEvent | null;
  generation: GenerationProgressEvent | null;
  busy: "download" | "speech" | null;
  notice: string | null;
  noticeKind: "error" | "ok";
  settingsOpen: boolean;
  addVoiceOpen: boolean;
  historyOpen: boolean;
  modelSetupOpen: boolean;
  preview: boolean;
  bootstrap: () => Promise<void>;
  refreshVoices: () => Promise<void>;
  refreshHistory: () => Promise<void>;
  refreshSecrets: () => Promise<void>;
  setNotice: (notice: string | null, kind?: "error" | "ok") => void;
  setDraft: (draft: string) => void;
  setCueInsertAt: (index: number | null) => void;
  insertCue: (payload: CuePayload) => void;
  clearPendingCue: () => void;
  insertText: (text: string) => void;
  clearPendingInsert: () => void;
  setSelectedVoiceId: (id: string | null) => void;
  setActiveOutput: (record: GenerationRecord | null) => void;
  setDownload: (event: DownloadProgressEvent | null) => void;
  setGeneration: (event: GenerationProgressEvent | null) => void;
  setSettingsOpen: (open: boolean) => void;
  setAddVoiceOpen: (open: boolean) => void;
  setHistoryOpen: (open: boolean) => void;
  setModelSetupOpen: (open: boolean) => void;
  pinCompare: (slot: "a" | "b") => void;
  clearCompare: () => void;
  agree: () => Promise<void>;
  saveToken: (token: string) => Promise<void>;
  clearToken: () => Promise<void>;
  saveOpenai: (token: string) => Promise<void>;
  clearOpenai: () => Promise<void>;
  saveGemini: (token: string) => Promise<void>;
  clearGemini: () => Promise<void>;
  saveSettings: (patch: Partial<AppSettings>) => Promise<void>;
  startDownload: (token?: string, repo?: string) => Promise<void>;
  stopDownload: () => Promise<void>;
  refreshDictation: () => Promise<void>;
  setDictationDownload: (event: DownloadProgressEvent | null) => void;
  startDictationDownload: () => Promise<void>;
  removeVoice: (id: string) => Promise<void>;
  speak: () => Promise<void>;
  stopSpeech: () => Promise<void>;
  removeGeneration: (id: string) => Promise<void>;
  exportGeneration: (id: string, destPath: string) => Promise<void>;
  unload: () => Promise<void>;
};

export const useAppStore = create<StudioState>((set, get) => ({
  settings: null,
  secrets: fallbackSecrets,
  model: null,
  voices: [],
  history: [],
  selectedVoiceId: null,
  activeOutput: null,
  compareA: null,
  compareB: null,
  draft: "",
  cueInsertAt: null,
  pendingCue: null,
  pendingInsert: null,
  dictation: null,
  dictationDownload: null,
  download: null,
  generation: null,
  busy: null,
  notice: null,
  noticeKind: "error",
  settingsOpen: false,
  addVoiceOpen: false,
  historyOpen: false,
  modelSetupOpen: false,
  preview: false,
  bootstrap: async () => {
    if (!isTauri()) {
      set((state) => ({
        settings: state.settings?.consentAccepted ? state.settings : fallbackSettings,
        preview: true,
      }));
      return;
    }
    try {
      const [settings, model, rawVoices, history, secrets, dictation] = await Promise.all([
        getSettings(),
        getModelStatus(),
        listVoiceProfiles(),
        listGenerations(40),
        getProviderSecrets(),
        getDictationStatus().catch(() => null),
      ]);
      const voices = rawVoices.map((voice) => ({
        ...voice,
        styleRefs: voice.styleRefs ?? {},
      }));
      set({
        settings,
        model,
        voices,
        history,
        secrets,
        dictation,
        selectedVoiceId: voices[0]?.id ?? null,
        preview: false,
      });
    } catch (error) {
      set({ notice: toAppError(error).message });
    }
  },
  refreshVoices: async () => {
    if (!isTauri()) return;
    const voices = (await listVoiceProfiles()).map((voice) => ({
      ...voice,
      styleRefs: voice.styleRefs ?? {},
    }));
    set({ voices });
  },
  refreshHistory: async () => {
    if (!isTauri()) return;
    const history = await listGenerations(40);
    set({ history });
  },
  refreshSecrets: async () => {
    if (!isTauri()) return;
    const secrets = await getProviderSecrets();
    set({ secrets });
  },
  setNotice: (notice, noticeKind = "error") => set({ notice, noticeKind }),
  setDraft: (draft) => set({ draft }),
  setCueInsertAt: (cueInsertAt) => set({ cueInsertAt }),
  insertCue: (payload) => set({ pendingCue: payload }),
  clearPendingCue: () => set({ pendingCue: null }),
  insertText: (text) => set({ pendingInsert: text }),
  clearPendingInsert: () => set({ pendingInsert: null }),
  setSelectedVoiceId: (selectedVoiceId) => set({ selectedVoiceId }),
  setActiveOutput: (activeOutput) => set({ activeOutput }),
  setDownload: (download) => set({ download }),
  setGeneration: (generation) => set({ generation }),
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
  setAddVoiceOpen: (addVoiceOpen) => set({ addVoiceOpen }),
  setHistoryOpen: (historyOpen) => set({ historyOpen }),
  setModelSetupOpen: (modelSetupOpen) => set({ modelSetupOpen }),
  pinCompare: (slot) => {
    const record = slot === "a" ? get().compareA : get().compareB;
    if (!record) return;
    set({ activeOutput: record, notice: null, noticeKind: "ok" });
  },
  clearCompare: () => set({ compareA: null, compareB: null }),
  agree: async () => {
    if (!isTauri()) {
      set({ settings: { ...(get().settings ?? fallbackSettings), consentAccepted: true } });
      return;
    }
    await acceptConsent();
    const settings = await getSettings();
    set({ settings });
  },
  saveToken: async (token) => {
    await saveHfToken(token);
    const [model, secrets] = await Promise.all([getModelStatus(), getProviderSecrets()]);
    set({ model, secrets });
  },
  clearToken: async () => {
    await clearHfToken();
    const [model, secrets] = await Promise.all([getModelStatus(), getProviderSecrets()]);
    set({ model, secrets });
  },
  saveOpenai: async (token) => {
    await saveOpenaiKey(token);
    const secrets = await getProviderSecrets();
    set({ secrets });
  },
  clearOpenai: async () => {
    await clearOpenaiKey();
    const secrets = await getProviderSecrets();
    set({ secrets });
  },
  saveGemini: async (token) => {
    await saveGeminiKey(token);
    const secrets = await getProviderSecrets();
    set({ secrets });
  },
  clearGemini: async () => {
    await clearGeminiKey();
    const secrets = await getProviderSecrets();
    set({ secrets });
  },
  saveSettings: async (patch) => {
    if (!isTauri()) {
      const current = get().settings ?? fallbackSettings;
      set({ settings: { ...current, ...patch } });
      return;
    }
    const settings = await updateSettings(patch);
    set({ settings });
  },
  startDownload: async (token, repo) => {
    set({ busy: "download", notice: null, download: null });
    try {
      const model = await downloadIndicf5Model(token, repo);
      // Keep the setup guide open: dictation and the first voice come next.
      set({ model, busy: null, download: null });
    } catch (error) {
      const appError = toAppError(error);
      set({
        busy: null,
        notice: appError.code === "DOWNLOAD_CANCELLED" ? null : appError.message,
      });
      const model = await getModelStatus().catch(() => get().model);
      set({ model });
    }
  },
  stopDownload: async () => {
    await cancelModelDownload();
    set({ busy: null });
  },
  refreshDictation: async () => {
    if (!isTauri()) return;
    const dictation = await getDictationStatus().catch(() => get().dictation);
    set({ dictation });
  },
  setDictationDownload: (dictationDownload) => set({ dictationDownload }),
  startDictationDownload: async () => {
    const current = get().dictation;
    set({
      notice: null,
      dictationDownload: null,
      dictation: current ? { ...current, state: "downloading" } : current,
    });
    try {
      const dictation = await downloadDictationModel();
      set({ dictation, dictationDownload: null });
    } catch (error) {
      const appError = toAppError(error);
      set({
        dictationDownload: null,
        notice: appError.code === "DOWNLOAD_CANCELLED" ? null : appError.message,
      });
      await get().refreshDictation();
    }
  },
  removeVoice: async (id) => {
    await deleteVoiceProfile(id);
    const voices = (await listVoiceProfiles()).map((voice) => ({
      ...voice,
      styleRefs: voice.styleRefs ?? {},
    }));
    const history = await listGenerations(40);
    set((state) => ({
      voices,
      history,
      selectedVoiceId: state.selectedVoiceId === id ? (voices[0]?.id ?? null) : state.selectedVoiceId,
    }));
  },
  speak: async () => {
    const { selectedVoiceId, draft, settings, activeOutput, compareA } = get();
    if (!selectedVoiceId || !draft.trim()) return;
    set({ busy: "speech", notice: null, generation: null });
    try {
      const record = await generateSpeech({
        voiceProfileId: selectedVoiceId,
        text: draft,
        normalizeNumbers: settings?.normalizeNumbers ?? true,
      });
      const history = await listGenerations(40);
      const previous = activeOutput;
      set({
        activeOutput: record,
        history,
        busy: null,
        generation: null,
        compareA: previous ?? compareA ?? record,
        compareB: previous ? record : get().compareB,
      });
    } catch (error) {
      const appError = toAppError(error);
      set({
        busy: null,
        notice: appError.code === "GENERATION_CANCELLED" ? null : appError.message,
      });
    }
  },
  stopSpeech: async () => {
    await cancelGeneration();
  },
  removeGeneration: async (id) => {
    await deleteGeneration(id);
    const history = await listGenerations(40);
    set((state) => ({
      history,
      activeOutput: state.activeOutput?.id === id ? null : state.activeOutput,
      compareA: state.compareA?.id === id ? null : state.compareA,
      compareB: state.compareB?.id === id ? null : state.compareB,
    }));
  },
  exportGeneration: async (id, destPath) => {
    await exportAudio(id, destPath);
  },
  unload: async () => {
    await unloadModelNow();
  },
}));
