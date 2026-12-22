import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Button } from "../../components/ui/button";
import { NativeSelect, NativeSelectOption } from "../../components/ui/native-select";
import EncodingSettings from "../components/EncodingSettings";
import Disclosure from "../components/Disclosure";
import { useConversion, type AppSettings } from "../components/ConversionContext";
import { useI18n } from "../lib/i18n";

type FfmpegStatus = { ffmpeg: string | null; ffprobe: string | null };
const hardwareChoices = [["software", "CPU only"], ["auto", "Auto (GPU → CPU)"], ["nvidia", "NVIDIA NVENC"], ["intel", "Intel Quick Sync"], ["amd", "AMD AMF"], ["vaapi", "VAAPI (Intel / AMD)"], ["apple", "Apple VideoToolbox"]] as const;

export default function Settings() {
  const { t } = useI18n();
  const { settings, saveSettings, hardwareStatus, hardwareChecking, hardwareError, refreshHardware } = useConversion();
  const [draft, setDraft] = useState(settings);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState("");
  const [status, setStatus] = useState<FfmpegStatus | null>(null);
  const [statusError, setStatusError] = useState("");
  const [checking, setChecking] = useState(false);
  function edit(patch: Partial<AppSettings>) { setSaved(false); setDraft(current => ({ ...current, ...patch })); }
  async function checkFfmpeg() {
    if (!isTauri()) { setStatusError("FFmpeg status is available in the desktop app."); return; }
    setChecking(true); setStatusError("");
    try { setStatus(await invoke<FfmpegStatus>("ffmpeg_status")); }
    catch (reason) { setStatus(null); setStatusError(String(reason)); }
    finally { setChecking(false); }
  }
  useEffect(() => { void checkFfmpeg(); }, []);
  async function save() {
    setSaving(true); setError(""); setSaved(false);
    try { await saveSettings(draft); setSaved(true); }
    catch (reason) { setError(String(reason)); }
    finally { setSaving(false); }
  }
  const naming = draft.naming;
  const example = naming.mode === "prefix" ? `${naming.text}video` : naming.mode === "suffix" ? `video${naming.text}` : "video";
  const threadChoices = Array.from(new Set([1, 2, 4, 8, 16, 32, 64, ...(draft.threads ? [draft.threads] : [])])).sort((a, b) => a - b);
  const bitrates = Array.from(new Set([64, 96, 128, 160, 192, 256, 320, ...(draft.audioBitrate ? [draft.audioBitrate] : [])])).sort((a, b) => a - b);
  return <section className="page settings-page">
    <h1>{t("Settings")}</h1>
    <form onSubmit={event => { event.preventDefault(); void save(); }}>
      <section className="settings-group" aria-labelledby="performance-heading">
        <h2 id="performance-heading">{t("Performance")}</h2>
        <p className="settings-hint">{t("Hardware acceleration and CPU threads apply to every file in the queue.")}</p>
        <fieldset disabled={saving} className="global-performance-fields">
          <label>{t("Hardware acceleration")}<NativeSelect aria-label={t("Hardware acceleration")} value={draft.hardware} onChange={event => edit({ hardware: event.target.value as AppSettings["hardware"] })}>
            {hardwareChoices.map(([id, label]) => <NativeSelectOption key={id} value={id} disabled={hardwareStatus.find(item => item.id === id)?.available === false}>{t(label)}{hardwareStatus.find(item => item.id === id)?.available === false ? ` · ${t("Unavailable")}` : ""}</NativeSelectOption>)}
          </NativeSelect></label>
          <label>{t("CPU threads per file")}<NativeSelect aria-label={t("CPU threads per file")} value={draft.threads ?? ""} onChange={event => edit({ threads: event.target.value ? Number(event.target.value) : null })}>
            <NativeSelectOption value="">{t("Auto")}</NativeSelectOption>{threadChoices.map(value => <NativeSelectOption key={value} value={value}>{value}</NativeSelectOption>)}
          </NativeSelect></label>
          <label>{t("Parallel files")}<NativeSelect aria-label={t("Parallel files")} value={draft.parallelJobs} onChange={event => edit({ parallelJobs: Number(event.target.value) })}>
            {Array.from({ length: 8 }, (_, index) => index + 1).map(value => <NativeSelectOption key={value} value={value}>{value}</NativeSelectOption>)}
          </NativeSelect></label>
        </fieldset>
        <p className="settings-hint performance-hint">{t("GPU encoding applies to MP4, MKV and MOV. Other formats use CPU.")}</p>
        <Disclosure label={t("Hardware availability")} className="hardware-diagnostics">
          <Button type="button" variant="outline" size="sm" disabled={hardwareChecking} onClick={() => void refreshHardware()}>{t(hardwareChecking ? "Checking…" : "Refresh")}</Button>
          {hardwareError && <p className="conversion-error" role="alert">{t("Hardware check failed")}: {hardwareError}</p>}
          {hardwareStatus.length > 0 ? <ul className="hardware-list">{hardwareStatus.map(item => <li key={item.id}><span>{item.name}</span><span className={item.available ? "hardware-available" : ""}>{t(item.available ? "Available" : "Unavailable")}</span>{item.reason && <Disclosure label={t("Details")}><small>{t(item.reason)}</small></Disclosure>}</li>)}</ul> : <p className="settings-hint">{t(hardwareChecking ? "Checking hardware…" : "Not checked")}</p>}
        </Disclosure>
      </section>
      <section className="settings-group" aria-labelledby="defaults-heading">
        <h2 id="defaults-heading">{t("Default conversion options")}</h2>
        <p className="settings-hint">{t("Used when starting a new queue.")}</p>
        <EncodingSettings options={draft.defaultEncoding} disabled={saving} onChange={patch => edit({ defaultEncoding: { ...draft.defaultEncoding, ...patch } })} />
      </section>
      <section className="settings-group" aria-labelledby="naming-heading">
        <h2 id="naming-heading">{t("Conversion name format")}</h2>
        <div className="settings-naming">
          <label>{t("Output filename")}<NativeSelect value={naming.mode} onChange={event => edit({ naming: { ...naming, mode: event.target.value as AppSettings["naming"]["mode"] } })}>
            <NativeSelectOption value="suffix">{t("Add text to the end")}</NativeSelectOption><NativeSelectOption value="prefix">{t("Add text to the start")}</NativeSelectOption><NativeSelectOption value="original">{t("Do not alter text")}</NativeSelectOption>
          </NativeSelect></label>
          {naming.mode !== "original" && <label>{t(naming.mode === "prefix" ? "Prefix text" : "Suffix text")}<input required value={naming.text} onChange={event => edit({ naming: { ...naming, text: event.target.value } })} /></label>}
        </div>
        <p className="settings-hint">{t("Example: {name}.webm. If the name already exists, zconv adds a number.", { name: example })}</p>
      </section>
      <section className="settings-group" aria-labelledby="extra-heading">
        <h2 id="extra-heading">{t("Advanced options")}</h2>
        <Disclosure label={t("Additional audio settings")} className="advanced-audio">
          <label>{t("Audio bitrate")}<NativeSelect aria-label={t("Audio bitrate")} value={draft.audioBitrate ?? ""} disabled={saving} onChange={event => edit({ audioBitrate: event.target.value ? Number(event.target.value) : null })}>
            <NativeSelectOption value="">{t("Auto")}</NativeSelectOption>{bitrates.map(value => <NativeSelectOption key={value} value={value}>{t("{value} kbps", { value })}</NativeSelectOption>)}
          </NativeSelect></label>
          <p className="settings-hint">{t("Audio bitrate depends on the format and source channels. Use Auto for compatibility. WAV and FLAC ignore this setting.")}</p>
        </Disclosure>
        <Disclosure label={t("Additional FFmpeg options")}>
          <p id="extra-ffmpeg-hint" className="settings-hint">{t("Enter one option and its value per line. These options can override the settings above. FFmpeg checks the values during conversion.")}</p>
          <textarea aria-label={t("Additional FFmpeg options")} aria-describedby="extra-ffmpeg-hint" rows={4} spellCheck={false} placeholder={"-g 120\n-b:a 128k"} value={draft.extraOptions} disabled={saving} onChange={event => edit({ extraOptions: event.target.value })} />
          <Disclosure className="settings-hint" label={t("Supported options")}><code>-crf, -preset, -cpu-used, -threads, -b:v, -b:a, -maxrate, -bufsize, -g, -profile:v, -level:v, -pix_fmt, -ar, -ac, -movflags, -metadata</code></Disclosure>
        </Disclosure>
      </section>
      <div className="settings-save">{error && <p className="conversion-error" role="alert">{error}</p>}{saved && <p className="settings-hint" role="status">{t("Settings saved.")}</p>}<Button type="submit" disabled={saving}>{t(saving ? "Saving…" : "Save settings")}</Button></div>
    </form>
    <section className="settings-group" aria-labelledby="ffmpeg-heading">
      <div className="settings-status-heading"><h2 id="ffmpeg-heading">{t("FFmpeg status")}</h2><Button variant="outline" size="sm" disabled={checking} onClick={() => void checkFfmpeg()}>{t(checking ? "Checking…" : "Refresh")}</Button></div>
      {statusError && <p className="settings-hint">{t(statusError)}</p>}
      {status && <dl className="settings-tool-status"><dt>FFmpeg</dt><dd>{status.ffmpeg ? `${t("Available")} · ${status.ffmpeg}` : t("Unavailable")}</dd><dt>FFprobe</dt><dd>{status.ffprobe ? `${t("Available")} · ${status.ffprobe}` : t("Unavailable")}</dd></dl>}
    </section>
  </section>;
}
