// Exact TS mirrors of Rust DTOs. serde rename_all = "camelCase".

export type ModelStatusState = "missing" | "downloading" | "ready" | "corrupted";

export interface ModelStatus {
  state: ModelStatusState;
  activeModelPath: string | null;
  modelName: string;
  installedSizeBytes: number;
  hasHfToken: boolean;
}

export interface DownloadProgressEvent {
  fileName: string;
  fileIndex: number;
  totalFiles: number;
  downloadedBytes: number;
  totalBytes: number;
  overallPercent: number;
  speedBytesPerSec: number;
  phase?: "downloading" | "retrying" | "verifying";
  retryInSecs?: number;
}

export interface StyleRef {
  audioPath: string;
  refText: string;
  durationSec: number;
}

export interface VoiceProfile {
  id: string;
  name: string;
  audioPath: string;
  refText: string;
  durationSec: number;
  createdAt: string;
  scriptLanguage: "ta" | "hi" | "kn" | "ml" | "te";
  styleRefs: Record<string, StyleRef>;
}

export interface AudioValidationResult {
  isValid: boolean;
  durationSec: number;
  peakAmplitude: number;
  rmsDb: number;
  warnings: string[];
}

export interface GenerationRequest {
  voiceProfileId: string;
  text: string;
  normalizeNumbers: boolean;
}

export interface GenerationProgressEvent {
  jobId: string;
  stage: "loading_model" | "synthesizing" | "stitching" | "done";
  currentChunk: number;
  totalChunks: number;
  percent: number;
}

export interface GenerationRecord {
  id: string;
  voiceProfileId: string;
  inputText: string;
  normalizedText: string;
  audioPath: string;
  durationSec: number;
  generationTimeMs: number;
  createdAt: string;
}

export type TtsProvider = "local" | "openai" | "gemini" | "ollama";

export interface AppSettings {
  consentAccepted: boolean;
  computeDevice: "auto" | "mps" | "cpu";
  idleUnloadMinutes: number;
  uiLanguage: "en" | "ta" | "hi" | "kn" | "ml" | "te";
  normalizeNumbers: boolean;
  tanglishAssist: boolean;
  ttsProvider: TtsProvider;
  openaiVoice: string;
  geminiVoice: string;
  ollamaHost: string;
  ollamaModel: string;
  ollamaVoice: string;
  activeModelPath: string | null;
}

export interface ProviderSecrets {
  hasHfToken: boolean;
  hasOpenaiKey: boolean;
  hasGeminiKey: boolean;
}

export interface AppError {
  code:
    | "CONSENT_REQUIRED"
    | "MODEL_NOT_INSTALLED"
    | "HF_AUTH_FAILED"
    | "DOWNLOAD_FAILED"
    | "DOWNLOAD_CANCELLED"
    | "INVALID_AUDIO"
    | "ENGINE_BUSY"
    | "ENGINE_CRASHED"
    | "GENERATION_CANCELLED"
    | "IO_ERROR"
    | "DB_ERROR";
  message: string;
}

export interface EngineStatusEvent {
  status: "idle" | "loading" | "ready" | "unloaded" | "error";
  device: string;
}

export interface DictationStatus {
  state: "missing" | "downloading" | "ready" | "corrupted";
  modelName: string;
  installedSizeBytes: number;
  downloadSizeBytes: number;
}

export type HfAccessStatus =
  | "ok"
  | "noToken"
  | "badFormat"
  | "invalid"
  | "needsTerms"
  | "needsGatedScope"
  | "emailUnverified"
  | "offline";

export interface HfAccess {
  status: HfAccessStatus;
  userName: string | null;
  message: string;
}

export interface PreflightCheck {
  id: "platform" | "memory" | "disk";
  level: "ok" | "warn" | "block";
  message: string;
}

export interface Preflight {
  os: string;
  osVersion: string;
  arch: string;
  ramBytes: number;
  freeDiskBytes: number;
  neededDiskBytes: number;
  checks: PreflightCheck[];
}

export interface RuntimeStatus {
  state: "missing" | "installing" | "ready" | "unsupported";
  /** False when this build already includes the engine. */
  needed: boolean;
  runtimeId: string;
  installedBytes: number;
  downloadBytes: number;
}

export interface RuntimeProgress {
  stage: "python" | "packages" | "engine" | "check" | "done";
  percent: number;
  detail: string;
}
