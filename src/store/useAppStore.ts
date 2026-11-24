import { create } from "zustand";
import {
  acceptConsent,
  cancelGeneration,
  cancelModelDownload,
  clearHfToken,
  deleteGeneration,
  deleteVoiceProfile,
  downloadIndicf5Model,
  exportAudio,
  generateSpeech,
  getModelStatus,
  getSettings,
  isTauri,
  listGenerations,
  listVoiceProfiles,
  saveHfToken,
  toAppError,
  unloadModelNow,
  updateSettings,
} from "../api/tauri";
import type {
  AppSettings,
  DownloadProgressEvent,
  GenerationProgressEvent,
  GenerationRecord,
  ModelStatus,
  VoiceProfile,
} from "../types/ipc";

export const fallbackSettings: AppSettings = {
  consentAccepted: false,
  computeDevice: "auto",
  idleUnloadMinutes: 10,
  uiLanguage: "en",
  normalizeNumbers: true,
  activeModelPath: null,
};

type StudioState = {
  settings: AppSettings | null;
  model: ModelStatus | null;
  voices: VoiceProfile[];
  history: GenerationRecord[];
  selectedVoiceId: string | null;
  activeOutput: GenerationRecord | null;
  draft: string;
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
  setNotice: (notice: string | null, kind?: "error" | "ok") => void;
  setDraft: (draft: string) => void;
  setSelectedVoiceId: (id: string | null) => void;
  setActiveOutput: (record: GenerationRecord | null) => void;
  setDownload: (event: DownloadProgressEvent | null) => void;
  setGeneration: (event: GenerationProgressEvent | null) => void;
  setSettingsOpen: (open: boolean) => void;
  setAddVoiceOpen: (open: boolean) => void;
  setHistoryOpen: (open: boolean) => void;
  setModelSetupOpen: (open: boolean) => void;
  agree: () => Promise<void>;
  saveToken: (token: string) => Promise<void>;
  clearToken: () => Promise<void>;
  saveSettings: (patch: Partial<AppSettings>) => Promise<void>;
  startDownload: (token?: string) => Promise<void>;
  stopDownload: () => Promise<void>;
  removeVoice: (id: string) => Promise<void>;
  speak: () => Promise<void>;
  stopSpeech: () => Promise<void>;
  removeGeneration: (id: string) => Promise<void>;
  exportGeneration: (id: string, destPath: string) => Promise<void>;
  unload: () => Promise<void>;
};

export const useAppStore = create<StudioState>((set, get) => ({
  settings: null,
  model: null,
  voices: [],
  history: [],
  selectedVoiceId: null,
  activeOutput: null,
  draft: "",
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
      const [settings, model, voices, history] = await Promise.all([
        getSettings(),
        getModelStatus(),
        listVoiceProfiles(),
        listGenerations(40),
      ]);
      set({
        settings,
        model,
        voices,
        history,
        selectedVoiceId: voices[0]?.id ?? null,
        preview: false,
      });
    } catch (error) {
      set({ notice: toAppError(error).message });
    }
  },
  refreshVoices: async () => {
    if (!isTauri()) return;
    const voices = await listVoiceProfiles();
    set({ voices });
  },
  refreshHistory: async () => {
    if (!isTauri()) return;
    const history = await listGenerations(40);
    set({ history });
  },
  setNotice: (notice, noticeKind = "error") => set({ notice, noticeKind }),
  setDraft: (draft) => set({ draft }),
  setSelectedVoiceId: (selectedVoiceId) => set({ selectedVoiceId }),
  setActiveOutput: (activeOutput) => set({ activeOutput }),
  setDownload: (download) => set({ download }),
  setGeneration: (generation) => set({ generation }),
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
  setAddVoiceOpen: (addVoiceOpen) => set({ addVoiceOpen }),
  setHistoryOpen: (historyOpen) => set({ historyOpen }),
  setModelSetupOpen: (modelSetupOpen) => set({ modelSetupOpen }),
  agree: async () => {
    if (!isTauri()) {
      set({ settings: { ...fallbackSettings, consentAccepted: true } });
      return;
    }
    await acceptConsent();
    const settings = await getSettings();
    set({ settings });
  },
  saveToken: async (token) => {
    await saveHfToken(token);
    const model = await getModelStatus();
    set({ model });
  },
  clearToken: async () => {
    await clearHfToken();
    const model = await getModelStatus();
    set({ model });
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
  startDownload: async (token) => {
    set({ busy: "download", notice: null, download: null });
    try {
      const model = await downloadIndicf5Model(token);
      set({ model, busy: null, download: null, modelSetupOpen: false });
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
  removeVoice: async (id) => {
    await deleteVoiceProfile(id);
    const voices = await listVoiceProfiles();
    const history = await listGenerations(40);
    set((state) => ({
      voices,
      history,
      selectedVoiceId: state.selectedVoiceId === id ? (voices[0]?.id ?? null) : state.selectedVoiceId,
    }));
  },
  speak: async () => {
    const { selectedVoiceId, draft, settings } = get();
    if (!selectedVoiceId || !draft.trim()) return;
    set({ busy: "speech", notice: null, generation: null });
    try {
      const record = await generateSpeech({
        voiceProfileId: selectedVoiceId,
        text: draft,
        normalizeNumbers: settings?.normalizeNumbers ?? true,
      });
      const history = await listGenerations(40);
      set({ activeOutput: record, history, busy: null, generation: null });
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
    }));
  },
  exportGeneration: async (id, destPath) => {
    await exportAudio(id, destPath);
  },
  unload: async () => {
    await unloadModelNow();
  },
}));
