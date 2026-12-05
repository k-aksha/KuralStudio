import { create } from "zustand";
import {
  cancelEngineRuntime,
  getPreflight,
  getRuntimeStatus,
  installEngineRuntime,
  isFirstEngineLoad,
  isTauri,
  toAppError,
} from "../api/tauri";
import type { EngineStatusEvent, Preflight, RuntimeProgress, RuntimeStatus } from "../types/ipc";

/** First-run setup state: computer checks, the engine runtime, engine loading. */
type SetupState = {
  preflight: Preflight | null;
  runtime: RuntimeStatus | null;
  runtimeProgress: RuntimeProgress | null;
  runtimeError: string | null;
  engineStatus: EngineStatusEvent["status"] | null;
  /** The engine has never loaded for this app version: first load is slow. */
  firstEngineLoad: boolean;
  refresh: () => Promise<void>;
  installRuntime: (repair?: boolean) => Promise<boolean>;
  cancelRuntime: () => Promise<void>;
  setRuntimeProgress: (event: RuntimeProgress) => void;
  setEngineStatus: (status: EngineStatusEvent["status"]) => void;
};

export const useSetupStore = create<SetupState>((set, get) => ({
  preflight: null,
  runtime: null,
  runtimeProgress: null,
  runtimeError: null,
  engineStatus: null,
  firstEngineLoad: false,
  refresh: async () => {
    if (!isTauri()) return;
    const [preflight, runtime, firstEngineLoad] = await Promise.all([
      getPreflight().catch(() => get().preflight),
      getRuntimeStatus().catch(() => get().runtime),
      isFirstEngineLoad().catch(() => false),
    ]);
    set({ preflight, runtime, firstEngineLoad });
  },
  installRuntime: async (repair = false) => {
    const current = get().runtime;
    set({
      runtimeError: null,
      runtimeProgress: { stage: "python", percent: 0, detail: "" },
      runtime: current ? { ...current, state: "installing" } : current,
    });
    try {
      const runtime = await installEngineRuntime(repair);
      set({ runtime, runtimeProgress: null, firstEngineLoad: true });
      void get().refresh();
      return true;
    } catch (error) {
      const appError = toAppError(error);
      set({
        runtimeProgress: null,
        runtimeError: appError.code === "DOWNLOAD_CANCELLED" ? null : appError.message,
      });
      await get().refresh();
      return false;
    }
  },
  cancelRuntime: async () => {
    await cancelEngineRuntime();
  },
  setRuntimeProgress: (event) => set({ runtimeProgress: event }),
  setEngineStatus: (status) => {
    set({ engineStatus: status });
    if (status === "ready") set({ firstEngineLoad: false });
  },
}));

/** True once the local engine can run: installed, bundled, or not needed. */
export function runtimeReady(runtime: RuntimeStatus | null): boolean {
  return !runtime || !runtime.needed || runtime.state === "ready";
}
