import { invoke } from "@tauri-apps/api/core";
import { createPreviewCache } from "./preview-cache";
import type { VideoDimensions } from "./settings";

const nativeDimensions = createPreviewCache<VideoDimensions | null>();

export function readVideoDimensions(source: { path?: string; file?: File }): Promise<VideoDimensions | null> {
  if (source.path) {
    return nativeDimensions.get(source.path, () => invoke<VideoDimensions | null>("media_dimensions", { path: source.path }));
  }
  if (!source.file || source.file.type.startsWith("audio/")) return Promise.resolve(null);
  const file = source.file;
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const video = document.createElement("video");
    video.preload = "metadata";
    video.muted = true;
    video.setAttribute("aria-hidden", "true");
    video.style.cssText = "position:fixed;left:-10000px;top:0;width:1px;height:1px;pointer-events:none";
    document.body.appendChild(video);
    function finish(error?: Error) {
      clearTimeout(timer);
      const dimensions = video.videoWidth > 0 && video.videoHeight > 0 ? { width: video.videoWidth, height: video.videoHeight } : null;
      video.onloadedmetadata = null;
      video.onerror = null;
      video.removeAttribute("src");
      video.load();
      video.remove();
      URL.revokeObjectURL(url);
      if (error) reject(error);
      else resolve(dimensions);
    }
    const timer = setTimeout(() => finish(new Error("Video metadata timed out")), 10000);
    video.onloadedmetadata = () => finish();
    video.onerror = () => finish(new Error("Video metadata unavailable"));
    video.src = url;
    video.load();
  });
}
