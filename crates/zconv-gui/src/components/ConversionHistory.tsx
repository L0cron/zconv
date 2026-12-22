import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight } from "lucide-react";
import Disclosure from "./Disclosure";
import { useI18n } from "../lib/i18n";

type Stream = {
  kind: "video" | "audio";
  codec: string | null;
  width: number | null;
  height: number | null;
  frameRate: string | null;
  sampleRate: string | null;
  channels: number | null;
  bitRate: string | null;
};
type Media = {
  name: string;
  sizeBytes: number | null;
  info: { format: { name: string | null; duration: string | null; bitRate: string | null }; streams: Stream[] } | null;
};
type Entry = {
  timestampMs: number;
  status: "completed" | "failed" | "stopped";
  format: string;
  input: Media;
  output: Media | null;
  hardwareEncoder: string | null;
  elapsedMs: number | null;
  requestedWidth: number | null;
  requestedHeight: number | null;
  requestedFps: number | null;
};

const statusLabel = { completed: "Completed", failed: "Failed", stopped: "Stopped" };

function MediaDetails({ file, label }: { file: Media; label: string }) {
  const { t, language } = useI18n();
  const number = new Intl.NumberFormat(language, { maximumFractionDigits: 2 });
  const duration = Number(file.info?.format.duration);
  const bitrate = Number(file.info?.format.bitRate);
  const info = [
    file.info?.format.name,
    file.sizeBytes === null ? "" : t("{value} bytes", { value: number.format(file.sizeBytes) }),
    duration > 0 ? t("{value} s", { value: number.format(duration) }) : "",
    bitrate > 0 ? t("{value} kbps", { value: number.format(bitrate / 1000) }) : "",
  ].filter(Boolean);
  return <div className="history-media">
    <strong>{label}</strong>
    <p>{file.name}</p>
    {info.length > 0 && <p>{info.join(" · ")}</p>}
    {file.info?.streams.map((stream, index) => {
      const [numerator, denominator = "1"] = (stream.frameRate ?? "0").split("/");
      const fps = Number(numerator) / Number(denominator);
      const streamDetails = [
        stream.codec,
        stream.width && stream.height ? `${stream.width} × ${stream.height}` : "",
        stream.kind === "video" && fps > 0 && Number.isFinite(fps) ? t("{value} fps", { value: number.format(fps) }) : "",
        stream.sampleRate ? t("{value} Hz", { value: number.format(Number(stream.sampleRate)) }) : "",
        stream.channels ? t("Channels: {value}", { value: stream.channels }) : "",
      ].filter(Boolean);
      return streamDetails.length > 0 && <p key={index}>{streamDetails.join(" · ")}</p>;
    })}
  </div>;
}

export default function ConversionHistory({ running }: { running: boolean }) {
  const { t, language } = useI18n();
  const [open, setOpen] = useState(false);
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!open || running) return;
    let active = true;
    setError("");
    void invoke<Entry[]>("conversion_history").then(result => {
      if (active) setEntries(result);
    }).catch(reason => {
      if (active) setError(String(reason));
    });
    return () => { active = false; };
  }, [open, running]);

  const date = new Intl.DateTimeFormat(language, { dateStyle: "short", timeStyle: "short" });
  const time = new Intl.NumberFormat(language, { maximumFractionDigits: 2 });
  return <details className="disclosure conversion-history" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary><ChevronRight size={14} aria-hidden="true" /><span>{t("Conversion history")}</span></summary>
    <div className="disclosure-body">
      {error ? <p className="conversion-error" role="alert">{t("Could not read the conversion history")}: {error}</p>
        : entries === null ? <p className="settings-hint">{t(running ? "History updates after the queue finishes." : "Loading history…")}</p>
        : entries.length === 0 ? <p className="settings-hint">{t("No conversions saved yet.")}</p>
        : <ol className="history-list">{entries.map((entry, index) => {
          const label = [entry.input.name, entry.format.toUpperCase()].join(" → ");
          const details = [date.format(entry.timestampMs), t(statusLabel[entry.status])];
          if (entry.status === "completed") details.push(entry.hardwareEncoder ?? t("CPU"));
          if (entry.elapsedMs !== null) details.push(t("{value} s", { value: time.format(entry.elapsedMs / 1000) }));
          const requested = [
            entry.requestedWidth && entry.requestedHeight ? `${entry.requestedWidth} × ${entry.requestedHeight}` : "",
            entry.requestedFps ? t("{value} fps", { value: entry.requestedFps }) : "",
          ].filter(Boolean);
          return <li key={index}>
            <Disclosure label={<span className="history-summary"><strong>{label}</strong><small>{details.join(" · ")}</small></span>}>
              {requested.length > 0 && <p className="settings-hint">{t("Requested: {value}", { value: requested.join(" · ") })}</p>}
              <div className="history-files">
                <MediaDetails label={t("Source")} file={entry.input} />
                {entry.output && <MediaDetails label={t("Result")} file={entry.output} />}
              </div>
            </Disclosure>
          </li>;
        })}</ol>}
    </div>
  </details>;
}
