import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useNavigate } from "react-router";
import { Upload } from "lucide-react";
import { loadSettings, settingsKey, buildEncodingOptions, buildGlobalOptions, outputFilename, resolveEncodingOptions, type AppSettings, type EncodingOptions } from "../lib/settings";
import { readMediaInfo, type MediaInfo } from "../lib/media-dimensions";
import { createPreviewCache } from "../lib/preview-cache";

import { useI18n } from "../lib/i18n";

export { defaultEncodingOptions } from "../lib/settings";
export type { AppSettings, EncodingOptions } from "../lib/settings";

export const audioFormats = ["mp3", "wav", "flac", "ogg", "aac"];
export const videoFormats = ["mp4", "mkv", "webm", "mov", "avi"];
export type QueuedFile = { id: string; name: string; size?: number; path?: string; file?: File; format: string; encodingOptions?: EncodingOptions; media?: MediaInfo | null };
type OutputDestination = { kind: "file" | "directory"; path: string };

export function lacksRequiredAudio(file: QueuedFile): boolean {
  return audioFormats.includes(file.format) && file.media?.hasAudio === false;
}

function sourceDirectory(path: string): string {
  const slash = path.lastIndexOf("/");
  const separator = path.startsWith("/") ? slash : Math.max(slash, path.lastIndexOf("\\"));
  return path.slice(0, separator + 1);
}

export type BatchProgress = {
  current: number;
  total: number;
  completed: number;
  filename: string;
  fileProgress: number | null;
  overallProgress: number | null;
  etaSeconds: number | null;
  tasks?: { status: "queued" | "preparing" | "running" | "completed" | "failed" | "stopped"; progress: number | null; output: string | null; error: string | null }[];
};
export type HardwareStatus = { name: string; encoder: string; formats: string[]; available: boolean; reason: string | null };
type ConversionState = {
  hardwareStatus: HardwareStatus[];
  hardwareChecking: boolean;
  hardwareError: string;
  refreshHardware: () => Promise<void>;
  settings: AppSettings;
  updateSettings: (patch: Partial<AppSettings>) => void;
  historyError: string;
  encodingOptions: EncodingOptions;
  setEncodingOptions: Dispatch<SetStateAction<EncodingOptions>>;
  running: boolean;
  paused: boolean;
  stopped: boolean;
  stopping: boolean;
  controlBusy: boolean;
  controlError: string;
  togglePause: () => Promise<void>;
  stopConversion: () => Promise<void>;
  progress: BatchProgress | null;
  conversionError: string;
  outputs: string[];
  waitingForMedia: boolean;
  choosingDestination: boolean;
  destinationError: string;
  startConversion: () => Promise<void>;
  batchFiles: QueuedFile[];
  files: QueuedFile[];
  setFiles: Dispatch<SetStateAction<QueuedFile[]>>;
  format: string;
  setFormat: Dispatch<SetStateAction<string>>;
  addFiles: (files: FileList | null) => void;
  addPaths: (paths: string[]) => void;
};

type QueueState = Pick<ConversionState, "files" | "setFiles" | "format" | "setFormat" | "addFiles" | "addPaths" | "running" | "encodingOptions" | "setEncodingOptions">;
const QueueContext = createContext<QueueState | null>(null);
const ConversionContext = createContext<ConversionState | null>(null);

export function ConversionProvider({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  const [settings, setSettings] = useState(loadSettings);
  const settingsRef = useRef(settings);
  const [historyError, setHistoryError] = useState("");
  const [hardwareStatus, setHardwareStatus] = useState<HardwareStatus[]>([]);
  const hardwareRequest = useRef(false);
  const [hardwareChecking, setHardwareChecking] = useState(false);
  const [hardwareError, setHardwareError] = useState("");
  const [encodingOptions, setEncodingOptions] = useState(settings.defaultEncoding);
  const [files, setFiles] = useState<QueuedFile[]>([]);
  const mediaRequests = useRef(new Set<string>());
  const mediaReader = useRef(createPreviewCache<MediaInfo | null>());
  const [batchFiles, setBatchFiles] = useState<QueuedFile[]>([]);
  const [format, setFormat] = useState("");
  const [dragging, setDragging] = useState(false);
  const [dropError, setDropError] = useState("");
  const dragDepth = useRef(0);
  const navigate = useNavigate();
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<BatchProgress | null>(null);
  const [conversionError, setConversionError] = useState("");
  const [outputs, setOutputs] = useState<string[]>([]);
  const runningRef = useRef(false);
  const destinationRequest = useRef(false);
  const [choosingDestination, setChoosingDestination] = useState(false);
  const [destinationError, setDestinationError] = useState("");
  const [paused, setPaused] = useState(false);
  const [stopped, setStopped] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [controlBusy, setControlBusy] = useState(false);
  const [controlError, setControlError] = useState("");

  useEffect(() => {
    if (files.length === 0) setEncodingOptions(settings.defaultEncoding);
  }, [files.length, settings.defaultEncoding]);

  useEffect(() => {
    const pending = mediaRequests.current;
    for (const id of pending) if (!files.some(file => file.id === id)) pending.delete(id);
    for (const file of files) {
      if (file.media !== undefined || pending.has(file.id)) continue;
      pending.add(file.id);
      void mediaReader.current.get(file.id, () => readMediaInfo(file)).catch(() => null).then(media => {
        setFiles(current => current.some(item => item.id === file.id) ? current.map(item => item.id === file.id ? { ...item, media } : item) : current);
        pending.delete(file.id);
      });
    }
  }, [files]);

  async function refreshHardware() {
    if (!isTauri() || hardwareRequest.current) return;
    hardwareRequest.current = true;
    setHardwareChecking(true); setHardwareError("");
    try { setHardwareStatus(await invoke<HardwareStatus[]>("hardware_status", { refresh: true })); }
    catch (reason) { setHardwareError(String(reason)); }
    finally { hardwareRequest.current = false; setHardwareChecking(false); }
  }
  useEffect(() => {
    if (settings.gpuAcceleration) void refreshHardware();
  }, [settings.gpuAcceleration]);

  function updateSettings(patch: Partial<AppSettings>) {
    const next = { ...settingsRef.current, ...patch };
    localStorage.setItem(settingsKey, JSON.stringify(next));
    settingsRef.current = next;
    setSettings(next);
  }

  const queueRevision = JSON.stringify(files.map(file => ({ id: file.id, format: file.format, options: file.encodingOptions })));
  useEffect(() => {
    if (!runningRef.current) { setProgress(null); setBatchFiles([]); setOutputs([]); setConversionError(""); setControlError(""); setStopped(false); }
  }, [queueRevision, format, encodingOptions]);

  useEffect(() => {
    const stopOnUnload = () => {
      if (runningRef.current && isTauri()) void invoke("stop_conversion").catch(() => {});
    };
    window.addEventListener("pagehide", stopOnUnload);
    window.addEventListener("beforeunload", stopOnUnload);
    return () => {
      window.removeEventListener("pagehide", stopOnUnload);
      window.removeEventListener("beforeunload", stopOnUnload);
      // Covers component reloads during development; full reloads are also
      // stopped by the native page-load hook, independently of JS teardown.
      stopOnUnload();
    };
  }, []);

  const selected = files.filter(file => file.format && !lacksRequiredAudio(file));
  const waitingForMedia = selected.some(file =>
    file.path && file.media === undefined
    && (audioFormats.includes(file.format) || (file.encodingOptions ?? encodingOptions).resolution !== "original")
  );

  async function chooseDestination(): Promise<OutputDestination | null> {
    const first = selected[0];
    const directory = sourceDirectory(first.path ?? "");
    if (selected.length > 1) {
      const path = await open({ title: t("Choose output folder"), defaultPath: directory, directory: true, multiple: false });
      return typeof path === "string" ? { kind: "directory", path } : null;
    }
    const path = await save({
      title: t("Save converted file"),
      defaultPath: directory + outputFilename(first.name, first.format, settings.naming),
      filters: [{ name: first.format.toUpperCase(), extensions: [first.format] }],
    });
    if (!path) return null;
    const extension = `.${first.format}`;
    return { kind: "file", path: path.toLowerCase().endsWith(extension) ? path : path + extension };
  }

  async function startConversion() {
    if (runningRef.current || destinationRequest.current || !selected.length || waitingForMedia) return;
    if (!isTauri() || selected.some(file => !file.path)) {
      setConversionError("Open files in the desktop app to convert them.");
      return;
    }

    destinationRequest.current = true;
    setChoosingDestination(true);
    setDestinationError("");
    let destination: OutputDestination | null;
    try {
      destination = await chooseDestination();
    } catch (reason) {
      setDestinationError(`${t("Could not choose a save location")}: ${String(reason)}`);
      return;
    } finally {
      destinationRequest.current = false;
      setChoosingDestination(false);
    }
    if (!destination) return;

    setConversionError("");
    setHistoryError("");
    setBatchFiles(selected);
    runningRef.current = true;
    setRunning(true);
    setOutputs([]);
    setPaused(false);
    setStopped(false);
    setStopping(false);
    setControlError("");
    setProgress({ current: 1, total: selected.length, completed: 0, filename: selected[0].name, fileProgress: null, overallProgress: null, etaSeconds: null });
    const channel = new Channel<BatchProgress>();
    channel.onmessage = event => { if (runningRef.current) setProgress(event); };
    try {
      const result = await invoke<{ outputs: string[]; stopped: boolean; error: string | null; historyError: string | null; tasks: NonNullable<BatchProgress["tasks"]> }>("convert_batch", {
        files: selected.map(file => ({
          path: file.path,
          format: file.format,
          options: buildEncodingOptions(resolveEncodingOptions(file.encodingOptions ?? encodingOptions, file.media?.dimensions)),
        })),
        outputOptions: { naming: settings.naming, extraOptions: settings.extraOptions, destination },
        parallelJobs: settings.parallelJobs,
        globalOptions: { ...buildGlobalOptions(settings), recordHistory: settings.recordHistory },
        onProgress: channel,
      });
      setOutputs(result.outputs);
      if (result.tasks) setProgress(current => current ? { ...current, tasks: result.tasks, completed: result.outputs.length } : current);
      setStopped(result.stopped);
      setConversionError(result.error ?? "");
      setHistoryError(result.historyError ?? "");
    } catch (reason) {
      setConversionError(String(reason));
    } finally {
      runningRef.current = false;
      setRunning(false);
      setPaused(false);
      setStopping(false);
    }
  }

  async function togglePause() {
    if (!runningRef.current || controlBusy || stopping) return;
    setControlBusy(true);
    setControlError("");
    try {
      await invoke("set_conversion_paused", { paused: !paused });
      if (runningRef.current) setPaused(!paused);
    } catch (reason) {
      if (runningRef.current) setControlError(String(reason));
    } finally { setControlBusy(false); }
  }

  async function stopConversion() {
    if (!runningRef.current || stopping) return;
    setStopping(true);
    setControlError("");
    try { await invoke("stop_conversion"); }
    catch (reason) {
      if (runningRef.current) { setControlError(String(reason)); setStopping(false); }
    }
  }

  const addFiles = useCallback((incoming: FileList | null) => {
    if (runningRef.current || destinationRequest.current || !incoming?.length) return;
    const selected = Array.from(incoming);
    setFiles(current => [...current, ...selected.filter(file => !current.some(item => item.file?.name === file.name && item.file.size === file.size && item.file.lastModified === file.lastModified)).map(file => ({ id: crypto.randomUUID(), name: file.name, size: file.size, file, format }))]);
    navigate("/");
  }, [navigate, format]);

  const addPaths = useCallback((paths: string[]) => {
    if (runningRef.current || destinationRequest.current || !paths.length) return;
    setFiles(current => [...current, ...Array.from(new Set(paths)).filter(path => !current.some(file => file.path === path)).map(path => ({ id: crypto.randomUUID(), path, name: path.slice(sourceDirectory(path).length) || path, format }))]);
    navigate("/");
  }, [navigate, format]);

  useEffect(() => {
    function enter(event: DragEvent) {
      if (!event.dataTransfer?.types.includes("Files")) return;
      event.preventDefault();
      dragDepth.current++;
      if (!runningRef.current) setDragging(true);
    }
    function over(event: DragEvent) {
      if (event.dataTransfer?.types.includes("Files")) event.preventDefault();
    }
    function leave(event: DragEvent) {
      event.preventDefault();
      if (--dragDepth.current <= 0) { dragDepth.current = 0; setDragging(false); }
    }
    function drop(event: DragEvent) {
      event.preventDefault();
      dragDepth.current = 0;
      setDragging(false);
      addFiles(event.dataTransfer?.files ?? null);
    }
    window.addEventListener("dragenter", enter);
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragenter", enter);
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  }, [addFiles]);

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (disposed) return;
      setDragging(!runningRef.current && (payload.type === "enter" || payload.type === "over"));
      if (payload.type === "drop" && payload.paths.length) {
        addPaths(payload.paths);
      }
    }).then(stop => { if (disposed) stop(); else unlisten = stop; })
      .catch(() => { if (!disposed) setDropError("Drag and drop is unavailable. Click the upload area to select files."); });
    return () => { disposed = true; unlisten?.(); };
  }, [addPaths, t]);

  const queueState = useMemo(() => ({ files, setFiles, format, setFormat, addFiles, addPaths, running, encodingOptions, setEncodingOptions }), [files, format, addFiles, addPaths, running, encodingOptions]);
  return <QueueContext.Provider value={queueState}><ConversionContext.Provider value={{ hardwareStatus, hardwareChecking, hardwareError, refreshHardware, settings, updateSettings, historyError, encodingOptions, setEncodingOptions, batchFiles, paused, stopped, stopping, controlBusy, controlError, togglePause, stopConversion, running, progress, conversionError, outputs, waitingForMedia, choosingDestination, destinationError, startConversion, files, setFiles, format, setFormat, addFiles, addPaths }}>
    {children}
    {dragging && <div className="app-drop-overlay" aria-live="polite"><Upload size={56} strokeWidth={1.4} /><span>{t("Drop files anywhere")}</span></div>}
    {dropError && <div className="drop-error" role="alert">{t(dropError)}</div>}
  </ConversionContext.Provider></QueueContext.Provider>;
}

export function useConversion() {
  const context = useContext(ConversionContext);
  if (!context) throw new Error("ConversionProvider is required");
  return context;
}

export function useQueue() {
  const context = useContext(QueueContext);
  if (!context) throw new Error("ConversionProvider is required");
  return context;
}
