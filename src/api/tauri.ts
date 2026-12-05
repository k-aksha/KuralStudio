import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError,
  AppSettings,
  AudioValidationResult,
  DictationStatus,
  DownloadProgressEvent,
  EngineStatusEvent,
  HfAccess,
  Preflight,
  RuntimeProgress,
  RuntimeStatus,
  GenerationProgressEvent,
  GenerationRecord,
  GenerationRequest,
  ModelStatus,
  ProviderSecrets,
  VoiceProfile,
} from "../types/ipc";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const APP_ERROR_CODES = new Set<AppError["code"]>([
  "CONSENT_REQUIRED",
  "MODEL_NOT_INSTALLED",
  "HF_AUTH_FAILED",
  "DOWNLOAD_FAILED",
  "DOWNLOAD_CANCELLED",
  "INVALID_AUDIO",
  "ENGINE_BUSY",
  "ENGINE_CRASHED",
  "GENERATION_CANCELLED",
  "IO_ERROR",
  "DB_ERROR",
]);

export function isAppError(error: unknown): error is AppError {
  if (!error || typeof error !== "object") return false;
  const value = error as Partial<AppError>;
  return (
    typeof value.code === "string" &&
    typeof value.message === "string" &&
    APP_ERROR_CODES.has(value.code as AppError["code"])
  );
}

export function toAppError(error: unknown): AppError {
  if (isAppError(error)) return error;
  return {
    code: "IO_ERROR",
    message: "Something went wrong. Try again.",
  };
}

export function getSettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

export function updateSettings(settings: Partial<AppSettings>): Promise<AppSettings> {
  return invoke("update_settings", { settings });
}

export function acceptConsent(): Promise<void> {
  return invoke("accept_consent");
}

export function saveHfToken(token: string): Promise<void> {
  return invoke("save_hf_token", { token });
}

export function clearHfToken(): Promise<void> {
  return invoke("clear_hf_token");
}

export function getProviderSecrets(): Promise<ProviderSecrets> {
  return invoke("get_provider_secrets");
}

export function saveOpenaiKey(token: string): Promise<void> {
  return invoke("save_openai_key", { token });
}

export function clearOpenaiKey(): Promise<void> {
  return invoke("clear_openai_key");
}

export function saveGeminiKey(token: string): Promise<void> {
  return invoke("save_gemini_key", { token });
}

export function clearGeminiKey(): Promise<void> {
  return invoke("clear_gemini_key");
}

export function openModelPage(): Promise<void> {
  return invoke("open_model_page");
}

export function getModelStatus(): Promise<ModelStatus> {
  return invoke("get_model_status");
}

export function downloadIndicf5Model(token?: string, repo?: string): Promise<ModelStatus> {
  return invoke("download_indicf5_model", {
    token: token?.trim() || null,
    repo: repo?.trim() || null,
  });
}

export function cancelModelDownload(): Promise<void> {
  return invoke("cancel_model_download");
}

export function importCustomModel(folderPath: string): Promise<ModelStatus> {
  return invoke("import_custom_model", { folderPath });
}

export function listVoiceProfiles(): Promise<VoiceProfile[]> {
  return invoke("list_voice_profiles");
}

export function previewValidateAudio(sourcePath: string): Promise<AudioValidationResult> {
  return invoke("preview_validate_audio", { sourcePath });
}

export function createVoiceProfile(
  name: string,
  sourceAudioPath: string,
  refText: string,
  scriptLanguage: string,
): Promise<VoiceProfile> {
  return invoke("create_voice_profile", { name, sourceAudioPath, refText, scriptLanguage });
}

export function upsertVoiceStyleRef(
  voiceId: string,
  delivery: string,
  sourceAudioPath: string,
  refText: string,
): Promise<VoiceProfile> {
  return invoke("upsert_voice_style_ref", {
    voiceId,
    delivery,
    sourceAudioPath,
    refText,
  });
}

export function clearVoiceStyleRef(voiceId: string, delivery: string): Promise<VoiceProfile> {
  return invoke("clear_voice_style_ref", { voiceId, delivery });
}

export function deleteVoiceProfile(id: string): Promise<void> {
  return invoke("delete_voice_profile", { id });
}

export function generateSpeech(req: GenerationRequest): Promise<GenerationRecord> {
  return invoke("generate_speech", { req });
}

export function cancelGeneration(): Promise<void> {
  return invoke("cancel_generation");
}

export function listGenerations(limit: number): Promise<GenerationRecord[]> {
  return invoke("list_generations", { limit });
}

export function deleteGeneration(id: string): Promise<void> {
  return invoke("delete_generation", { id });
}

export function exportAudio(generationId: string, destPath: string): Promise<void> {
  return invoke("export_audio", { generationId, destPath });
}

export function unloadModelNow(): Promise<void> {
  return invoke("unload_model_now");
}

export function onDownloadProgress(
  handler: (event: DownloadProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<DownloadProgressEvent>("download-progress", (event) => handler(event.payload));
}

export function onGenerationProgress(
  handler: (event: GenerationProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<GenerationProgressEvent>("generation-progress", (event) => handler(event.payload));
}

export function onEngineStatus(handler: (event: EngineStatusEvent) => void): Promise<UnlistenFn> {
  return listen<EngineStatusEvent>("engine-status", (event) => handler(event.payload));
}

export function getDictationStatus(): Promise<DictationStatus> {
  return invoke("get_dictation_status");
}

export function downloadDictationModel(): Promise<DictationStatus> {
  return invoke("download_dictation_model");
}

/** `audioBase64` is a 16 kHz mono 16-bit WAV. Returns the recognised text. */
export function transcribeDictation(audioBase64: string, language: string): Promise<string> {
  return invoke("transcribe_dictation", { audioBase64, language });
}

export function onDictationDownloadProgress(
  handler: (event: DownloadProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<DownloadProgressEvent>("dictation-download-progress", (event) =>
    handler(event.payload),
  );
}

/** Check a token against IndicF5 without saving it or downloading anything. */
export function checkHfAccess(token?: string): Promise<HfAccess> {
  return invoke("check_hf_access", { token: token?.trim() || null });
}

export function getPreflight(): Promise<Preflight> {
  return invoke("get_preflight");
}

export function getRuntimeStatus(): Promise<RuntimeStatus> {
  return invoke("get_runtime_status");
}

export function installEngineRuntime(repair = false): Promise<RuntimeStatus> {
  return invoke("install_engine_runtime", { repair });
}

export function cancelEngineRuntime(): Promise<void> {
  return invoke("cancel_engine_runtime");
}

export function isFirstEngineLoad(): Promise<boolean> {
  return invoke("is_first_engine_load");
}

/** Plain-text report for support (no tokens, audio or scripts). */
export function getDiagnostics(): Promise<string> {
  return invoke("get_diagnostics");
}

export function onRuntimeProgress(handler: (event: RuntimeProgress) => void): Promise<UnlistenFn> {
  return listen<RuntimeProgress>("runtime-progress", (event) => handler(event.payload));
}
