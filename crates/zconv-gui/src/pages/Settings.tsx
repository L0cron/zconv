import { useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Button } from "../../components/ui/button";
import { NativeSelect, NativeSelectOption } from "../../components/ui/native-select";
import EncodingSettings from "../components/EncodingSettings";
import Disclosure from "../components/Disclosure";
import { useConversion, type AppSettings } from "../components/ConversionContext";
import { isValidNamingText, outputFilename } from "../lib/settings";
import { useI18n } from "../lib/i18n";

type FfmpegStatus = { ffmpeg: string | null; ffprobe: string | null };
const videoFormats = ["mp4", "mkv", "mov", "webm", "avi"];

type SettingSwitchProps = {
  id: string;
  label: string;
  description: string;
  checked: boolean;
  onChange: () => void;
};

function SettingSwitch({ id, label, description, checked, onChange }: SettingSwitchProps) {
  return <div className="settings-switch-row">
    <button type="button" className="settings-switch" role="switch" aria-checked={checked} aria-describedby={id} onClick={onChange}>
      <span>{label}</span><span className="switch-track" aria-hidden="true" />
    </button>
    <p id={id} className="settings-description">{description}</p>
  </div>;
}

export default function Settings() {
  const { t } = useI18n();
  const { settings, updateSettings, hardwareStatus, hardwareChecking, hardwareError, refreshHardware } = useConversion();
  const [nameText, setNameText] = useState(settings.naming.text);
  const [extraOptions, setExtraOptions] = useState(settings.extraOptions);
  const extraRevision = useRef(0);
  const [extraError, setExtraError] = useState("");
  const [saveError, setSaveError] = useState("");
  const [status, setStatus] = useState<FfmpegStatus | null>(null);
  const [statusError, setStatusError] = useState("");
  const [checking, setChecking] = useState(false);

  function save(patch: Partial<AppSettings>) {
    try { updateSettings(patch); setSaveError(""); }
    catch (error) { setSaveError(String(error)); }
  }

  async function saveExtraOptions() {
    if (extraOptions === settings.extraOptions) return;
    const revision = ++extraRevision.current;
    try {
      if (isTauri()) await invoke("validate_output_options", { options: { naming: settings.naming, extraOptions } });
      if (extraRevision.current === revision) save({ extraOptions });
    } catch (error) {
      if (extraRevision.current === revision) setExtraError(String(error));
    }
  }

  async function checkFfmpeg() {
    if (!isTauri()) { setStatusError("FFmpeg status is available in the desktop app."); return; }
    setChecking(true); setStatusError("");
    try { setStatus(await invoke<FfmpegStatus>("ffmpeg_status")); }
    catch (error) { setStatus(null); setStatusError(String(error)); }
    finally { setChecking(false); }
  }

  const naming = settings.naming;
  const validName = isValidNamingText(nameText);
  const example = outputFilename("video.mp4", "webm", { mode: naming.mode, text: nameText });
  const threads = Array.from(new Set([1, 2, 4, 8, 16, 32, 64, ...(settings.threads ? [settings.threads] : [])])).sort((a, b) => a - b);
  const bitrates = Array.from(new Set([64, 96, 128, 160, 192, 256, 320, ...(settings.audioBitrate ? [settings.audioBitrate] : [])])).sort((a, b) => a - b);
  const gpuFormats = videoFormats.filter(format => hardwareStatus.some(item => item.available && item.formats.includes(format)));
  const gpuNote = gpuFormats.map(format => format === "webm" ? "WebM" : format.toUpperCase()).join(", ");
  const gpuDescription = settings.gpuAcceleration && isTauri()
    ? hardwareChecking ? t("Checking hardware…")
      : hardwareError ? t("Hardware check failed. CPU will be used.")
      : hardwareStatus.length === 0 ? t("MP4, MKV, MOV, WebM and AVI when supported by your hardware. Audio uses the CPU.")
      : gpuFormats.length > 0 ? t("GPU available for: {formats}. CPU for the rest.", { formats: gpuNote })
      : t("No compatible GPU encoder found. CPU will be used.")
    : t("MP4, MKV, MOV, WebM and AVI when supported by your hardware. Audio uses the CPU.");

  return <section className="page settings-page">
    <header className="settings-header">
      <h1>{t("Settings")}</h1>
      <p>{t("Changes save automatically.")}</p>
    </header>
    {saveError && <p className="conversion-error" role="alert">{t("Could not save settings")}: {saveError}</p>}
    <div className="settings-switches">
      <SettingSwitch id="gpu-formats" label={t("GPU acceleration")} description={gpuDescription} checked={settings.gpuAcceleration}
        onChange={() => save({ gpuAcceleration: !settings.gpuAcceleration })} />
      <SettingSwitch id="conversion-history-note" label={t("Keep conversion history")}
        description={t("Save technical details locally. View past conversions in the queue.")}
        checked={settings.recordHistory} onChange={() => save({ recordHistory: !settings.recordHistory })} />
      <div className="settings-switch-row settings-parallel-row">
        <label>{t("Parallel files")}<NativeSelect aria-label={t("Parallel files")} value={settings.parallelJobs} onChange={event => save({ parallelJobs: Number(event.target.value) })}>
            {Array.from({ length: 8 }, (_, index) => index + 1).map(value => <NativeSelectOption key={value} value={value}>{value}</NativeSelectOption>)}
          </NativeSelect></label>
      </div>
    </div>

    <section className="settings-group settings-defaults" aria-labelledby="defaults-heading">
      <h2 id="defaults-heading">{t("Default conversion options")}</h2>
      <EncodingSettings options={settings.defaultEncoding} disabled={false}
        onChange={patch => save({ defaultEncoding: { ...settings.defaultEncoding, ...patch } })} />
    </section>

    <Disclosure label={t("Advanced options")} className="settings-advanced">
      <section className="settings-group" aria-labelledby="performance-heading">
        <h2 id="performance-heading">{t("Performance")}</h2>
        <div className="global-performance-fields">
          <label>{t("CPU threads per file")}<NativeSelect aria-label={t("CPU threads per file")} value={settings.threads ?? ""} onChange={event => save({ threads: event.target.value ? Number(event.target.value) : null })}>
            <NativeSelectOption value="">{t("Auto")}</NativeSelectOption>
            {threads.map(value => <NativeSelectOption key={value} value={value}>{value}</NativeSelectOption>)}
          </NativeSelect></label>
          <label>{t("Audio bitrate")}<NativeSelect aria-label={t("Audio bitrate")} value={settings.audioBitrate ?? ""} onChange={event => save({ audioBitrate: event.target.value ? Number(event.target.value) : null })}>
            <NativeSelectOption value="">{t("Auto")}</NativeSelectOption>
            {bitrates.map(value => <NativeSelectOption key={value} value={value}>{t("{value} kbps", { value })}</NativeSelectOption>)}
          </NativeSelect></label>
        </div>
      </section>
      <section className="settings-group" aria-labelledby="naming-heading">
        <h2 id="naming-heading">{t("Conversion name format")}</h2>
        <div className="settings-naming">
          <label>{t("Output filename")}<NativeSelect aria-label={t("Output filename")} value={naming.mode} onChange={event => save({ naming: { ...naming, mode: event.target.value as AppSettings["naming"]["mode"] } })}>
            <NativeSelectOption value="suffix">{t("Add text to the end")}</NativeSelectOption>
            <NativeSelectOption value="prefix">{t("Add text to the start")}</NativeSelectOption>
            <NativeSelectOption value="original">{t("Do not alter text")}</NativeSelectOption>
          </NativeSelect></label>
          {naming.mode !== "original" && <label>{t(naming.mode === "prefix" ? "Prefix text" : "Suffix text")}<input value={nameText} aria-invalid={!validName} aria-describedby="naming-note" onChange={event => {
            const text = event.target.value;
            setNameText(text);
            if (isValidNamingText(text)) save({ naming: { ...naming, text } });
          }} /></label>}
        </div>
        <p id="naming-note" className={!validName && naming.mode !== "original" ? "conversion-error" : "settings-hint"}>
          {!validName && naming.mode !== "original" ? t("Enter text valid in a filename.") : t("Example: {name}. If the name already exists, zconv adds a number.", { name: example })}
        </p>
      </section>
      <section className="settings-group">
        <Disclosure label={t("Additional FFmpeg options")}>
          <p id="extra-ffmpeg-hint" className="settings-hint">{t("Enter one option and its value per line. These options can override the settings above. FFmpeg checks the values during conversion.")}</p>
          <textarea aria-label={t("Additional FFmpeg options")} aria-describedby="extra-ffmpeg-hint" aria-invalid={Boolean(extraError)}
            rows={4} spellCheck={false} placeholder={"-g 120\n-b:a 128k"} value={extraOptions} onBlur={() => void saveExtraOptions()}
            onChange={event => { extraRevision.current++; setExtraError(""); setExtraOptions(event.target.value); }} />
          {extraError && <p className="conversion-error" role="alert">{extraError}</p>}
          <Disclosure className="settings-hint" label={t("Supported options")}><code>-crf, -preset, -cpu-used, -threads, -b:v, -b:a, -maxrate, -bufsize, -g, -profile:v, -level:v, -pix_fmt, -ar, -ac, -movflags, -metadata</code></Disclosure>
        </Disclosure>
      </section>
      <section className="settings-group">
        <Disclosure label={t("Diagnostics")}>
          <div className="settings-status-heading"><h2>{t("FFmpeg status")}</h2>
            <Button variant="outline" size="sm" disabled={checking} onClick={() => void checkFfmpeg()}>{t(checking ? "Checking…" : "Refresh")}</Button>
          </div>
          {statusError && <p className="settings-hint">{t(statusError)}</p>}
          {status && <dl className="settings-tool-status"><dt>FFmpeg</dt><dd>{status.ffmpeg ?? t("Unavailable")}</dd><dt>FFprobe</dt><dd>{status.ffprobe ?? t("Unavailable")}</dd></dl>}
          {isTauri() && <Disclosure label={t("Hardware availability")} className="hardware-diagnostics">
            <Button type="button" variant="outline" size="sm" disabled={hardwareChecking} onClick={() => void refreshHardware()}>{t(hardwareChecking ? "Checking…" : "Refresh")}</Button>
            {hardwareError && <p className="conversion-error" role="alert">{hardwareError}</p>}
            {hardwareStatus.length > 0 && <ul className="hardware-list">{hardwareStatus.map(item => <li key={item.encoder}>
              <span>{item.name} · <code>{item.encoder}</code></span><span className={item.available ? "hardware-available" : ""}>{t(item.available ? "Available" : "Unavailable")}</span>
              {item.reason && <Disclosure label={t("Details")}><small>{t(item.reason)}</small></Disclosure>}
            </li>)}</ul>}
          </Disclosure>}
        </Disclosure>
      </section>
    </Disclosure>
  </section>;
}
