export const resolutionProfiles = [
  { id: "original", width: null, height: null, label: "Original size" },
  { id: "360p", width: 640, height: 360, label: "640 × 360" },
  { id: "480p", width: 854, height: 480, label: "854 × 480" },
  { id: "720p", width: 1280, height: 720, label: "1280 × 720 · HD" },
  { id: "1080p", width: 1920, height: 1080, label: "1920 × 1080 · Full HD" },
  { id: "1440p", width: 2560, height: 1440, label: "2560 × 1440 · QHD" },
  { id: "2160p", width: 3840, height: 2160, label: "3840 × 2160 · 4K" },
] as const;
export type Resolution = typeof resolutionProfiles[number]["id"];
export type EncodingOptions = { resolution: Resolution; frameRate: number | null };
export type VideoDimensions = { width: number; height: number };
export const defaultEncodingOptions: EncodingOptions = { resolution: "original", frameRate: null };

export function isResolutionAvailable(resolution: Resolution, source: VideoDimensions | null | undefined): boolean {
  if (resolution === "original") return true;
  if (!source || !Number.isFinite(source.width) || !Number.isFinite(source.height) || source.width <= 0 || source.height <= 0) return false;
  const profile = resolutionProfiles.find(profile => profile.id === resolution);
  if (!profile?.width || !profile.height) return false;
  // Profiles are bounding boxes, swapped for portrait video, just like the encoder.
  // One limiting axis is sufficient, including widescreen sources such as 3840 × 1600.
  return Math.min(profile.width / Math.max(source.width, source.height), profile.height / Math.min(source.width, source.height)) <= 1;
}

export function resolveEncodingOptions(options: EncodingOptions, source: VideoDimensions | null | undefined): EncodingOptions {
  return isResolutionAvailable(options.resolution, source) ? options : { ...options, resolution: "original" };
}
export type AppSettings = {
  naming: { mode: "suffix" | "prefix" | "original"; text: string };
  defaultEncoding: EncodingOptions;
  gpuAcceleration: boolean;
  recordHistory: boolean;
  threads: number | null;
  audioBitrate: number | null;
  extraOptions: string;
  parallelJobs: number;
};
export function outputFilename(filename: string, format: string, naming: AppSettings["naming"]): string {
  const extension = filename.lastIndexOf(".");
  const stem = extension > 0 ? filename.slice(0, extension) : filename;
  const name = naming.mode === "prefix" ? naming.text + stem : naming.mode === "suffix" ? stem + naming.text : stem;
  return `${name}.${format}`;
}

export const settingsKey = "zconv.settings";

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : {};
}
function integer(value: unknown, min: number, max: number): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max ? value : null;
}

export function isValidNamingText(text: string): boolean {
  return Boolean(text.trim()) && !/[\p{Cc}/\\:*?"<>|]/u.test(text);
}

export function normalizeSettings(value: unknown): AppSettings {
  const stored = record(value);
  const naming = record(stored.naming);
  const options = record(stored.defaultEncoding);
  const legacyProfile = resolutionProfiles.find(profile => profile.height === integer(options.maxHeight, 16, 4320));
  const resolution = resolutionProfiles.find(profile => profile.id === options.resolution)?.id ?? legacyProfile?.id ?? "original";
  const hardware = stored.hardware ?? options.hardware;
  return {
    naming: {
      mode: naming.mode === "prefix" || naming.mode === "original" ? naming.mode : "suffix",
      text: typeof naming.text === "string" && isValidNamingText(naming.text) ? naming.text : "_converted",
    },
    defaultEncoding: { resolution, frameRate: integer(options.frameRate, 1, 240) },
    gpuAcceleration: typeof stored.gpuAcceleration === "boolean" ? stored.gpuAcceleration :
      ["auto", "nvidia", "intel", "amd", "vaapi", "apple", "v4l2"].includes(String(hardware)),
    recordHistory: stored.recordHistory === true,
    threads: integer(stored.threads ?? options.threads, 1, 64),
    audioBitrate: integer(stored.audioBitrate ?? options.audioBitrate, 32, 512),
    extraOptions: typeof stored.extraOptions === "string" ? stored.extraOptions : "",
    parallelJobs: integer(stored.parallelJobs, 1, 8) ?? 2,
  };
}

export function buildEncodingOptions(options: EncodingOptions) {
  const profile = resolutionProfiles.find(profile => profile.id === options.resolution) ?? resolutionProfiles[0];
  return { maxWidth: profile.width, maxHeight: profile.height, frameRate: options.frameRate };
}
export function buildGlobalOptions(settings: AppSettings) {
  return { hardware: settings.gpuAcceleration ? "auto" : "software", threads: settings.threads, audioBitrate: settings.audioBitrate };
}
export function loadSettings(): AppSettings {
  try { return normalizeSettings(JSON.parse(localStorage.getItem(settingsKey) ?? "null")); }
  catch { return normalizeSettings(null); }
}
