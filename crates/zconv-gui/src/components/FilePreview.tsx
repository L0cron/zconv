import { memo, useEffect, useState } from "react";
import { ImageOff, LoaderCircle, Music2 } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";

import { useI18n } from "../lib/i18n";
import { createPreviewCache } from "../lib/preview-cache";
const nativePreviews = createPreviewCache<Blob>();

type PreviewFile = { name: string; path?: string; file?: File };
const audioExtensions = /\.(mp3|wav|flac|ogg|aac|m4a|opus|wma)$/i;
const imageExtensions = /\.(png|jpe?g|gif|webp|avif|bmp|svg)$/i;

function FilePreview({ file }: { file: PreviewFile }) {
  const { t } = useI18n();
  const [preview, setPreview] = useState<string>();
  const [error, setError] = useState("");
  const isAudio = Boolean(file.file?.type.startsWith("audio/") || audioExtensions.test(file.name));

  useEffect(() => {
    setPreview(undefined);
    setError("");
    if (isAudio) return;
    let disposed = false;
    let finished = false;
    let source: string | undefined;
    let video: HTMLVideoElement | undefined;

    function releaseVideo() {
      if (!video) return;
      video.onloadeddata = null;
      video.onloadedmetadata = null;
      video.onseeked = null;
      video.oncanplay = null;
      video.onerror = null;
      video.pause();
      video.removeAttribute("src");
      video.load();
      video.remove();
    }

    function fail(reason: string) {
      if (disposed || finished) return;
      finished = true;
      clearTimeout(timer);
      releaseVideo();
      setError(reason);
    }

    const timer = setTimeout(() => fail("Preview timed out. The file may use an unsupported codec."), 20000);
    function complete(url: string) {
      if (disposed || finished) return;
      finished = true;
      clearTimeout(timer);
      setPreview(url);
      releaseVideo();
    }

    if (file.path) {
      nativePreviews.get(file.path, () => invoke<number[]>("media_thumbnail", { path: file.path }).then(bytes => new Blob([new Uint8Array(bytes)], { type: "image/png" }))).then(blob => {
        if (disposed || finished) return;
        source = URL.createObjectURL(blob);
        complete(source);
      }).catch(reason => fail(String(reason)));
    } else if (file.file) {
      source = URL.createObjectURL(file.file);
      if (file.file.type.startsWith("image/") || imageExtensions.test(file.name)) {
        complete(source);
      } else {
        video = document.createElement("video");
        video.preload = "auto";
        video.muted = true;
        video.playsInline = true;
        // Some webviews do not decode detached video elements.
        video.setAttribute("aria-hidden", "true");
        video.style.cssText = "position:fixed;left:-10000px;top:0;width:1px;height:1px;pointer-events:none";
        document.body.appendChild(video);
        let seeking = false;
        const capture = () => {
          if (disposed || finished || !video || seeking || video.readyState < 2 || !video.videoWidth) return;
          try {
            const canvas = document.createElement("canvas");
            const scale = Math.min(160 / video.videoWidth, 90 / video.videoHeight);
            canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
            canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
            const context = canvas.getContext("2d");
            if (!context) { fail("Cannot create a video preview."); return; }
            context.drawImage(video, 0, 0, canvas.width, canvas.height);
            complete(canvas.toDataURL("image/png"));
          } catch (reason) { fail(String(reason)); }
        };
        video.onloadedmetadata = () => {
          if (!video || finished || disposed) return;
          const time = Number.isFinite(video.duration) ? Math.min(1, video.duration / 2) : 0;
          if (time > 0) { seeking = true; video.currentTime = time; }
          else capture();
        };
        video.onseeked = () => { seeking = false; capture(); };
        video.onloadeddata = capture;
        video.oncanplay = capture;
        video.onerror = () => fail(video?.error?.message || "This webview cannot decode the video codec.");
        video.src = source;
        video.load();
      }
    } else {
      fail("No file source is available for this preview.");
    }
    return () => {
      disposed = true;
      clearTimeout(timer);
      releaseVideo();
      if (source) URL.revokeObjectURL(source);
    };
  }, [file.path, file.file, file.name, isAudio]);

  return (
    <span className="file-preview" title={error ? t(error) : undefined} aria-label={isAudio ? t("Audio file") : error ? `${t("Preview unavailable")}: ${t(error)}` : t(preview ? "Media preview" : "Loading preview")}>
      {preview && !error ? <img src={preview} alt={t("Preview of {name}", { name: file.name })} onError={() => setError("The preview image could not be loaded.")} /> : isAudio ? <Music2 size={22} /> : error ? <ImageOff size={22} /> : <LoaderCircle size={20} className="animate-spin" />}
    </span>
  );
}

export default memo(FilePreview);
