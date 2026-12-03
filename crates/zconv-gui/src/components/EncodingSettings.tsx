import { useRef } from "react";
import { RotateCcw } from "lucide-react";
import { Button } from "../../components/ui/button";
import { NativeSelect, NativeSelectOption } from "../../components/ui/native-select";
import { defaultEncodingOptions, isResolutionAvailable, resolutionProfiles, type EncodingOptions, type VideoDimensions } from "../lib/settings";
import { useI18n } from "../lib/i18n";

type SettingsProps = {
  options: EncodingOptions;
  disabled: boolean;
  onChange: (patch: Partial<EncodingOptions>) => void;
  mixedFields?: (keyof EncodingOptions)[];
  audioOnly?: boolean;
  sources?: (VideoDimensions | null | undefined)[];
};

export default function EncodingSettings({ options, disabled, onChange, mixedFields = [], audioOnly = false, sources }: SettingsProps) {
  const { t } = useI18n();
  const lastFrameRate = useRef(options.frameRate ?? 30);
  const fpsEnabled = options.frameRate !== null;
  const rates = Array.from(new Set([24, 25, 30, 50, 60, ...(options.frameRate ? [options.frameRate] : [])])).sort((a, b) => a - b);
  return <fieldset disabled={disabled || audioOnly} className="video-options">
    <label className="resolution-field">{t("Quality (resolution)")}
      <NativeSelect aria-label={t("Quality (resolution)")} value={mixedFields.includes("resolution") ? "mixed" : options.resolution} onChange={event => onChange({ resolution: event.target.value as EncodingOptions["resolution"] })}>
        {mixedFields.includes("resolution") && <NativeSelectOption value="mixed" disabled>{t("Mixed resolutions")}</NativeSelectOption>}
        {resolutionProfiles.map(profile => <NativeSelectOption key={profile.id} value={profile.id} disabled={profile.id !== "original" && sources !== undefined && !sources.some(source => isResolutionAvailable(profile.id, source))}>{t(profile.label)}</NativeSelectOption>)}
      </NativeSelect>
    </label>
    <div className="fps-setting">
      <button type="button" className="fps-toggle" role="switch" aria-checked={fpsEnabled} onClick={() => {
        if (options.frameRate !== null) lastFrameRate.current = options.frameRate;
        onChange({ frameRate: fpsEnabled ? null : lastFrameRate.current });
      }}><span className="switch-track" aria-hidden="true" /><span>{t("Change FPS")}</span></button>
      {fpsEnabled ? <NativeSelect aria-label={t("Video frame rate")} value={options.frameRate ?? 30} onChange={event => {
        lastFrameRate.current = Number(event.target.value);
        onChange({ frameRate: lastFrameRate.current });
      }}>{rates.map(rate => <NativeSelectOption key={rate} value={rate}>{t("{value} fps", { value: rate })}</NativeSelectOption>)}</NativeSelect> : <span className="fps-original">{t("Original frame rate")}</span>}
      {mixedFields.includes("frameRate") && <span className="fps-original">{t("Mixed frame rates")}</span>}
    </div>
    {audioOnly && <p className="video-options-hint">{t("Video quality and FPS do not apply to audio formats.")}</p>}
    <div className="video-options-actions"><Button type="button" variant="outline" size="sm" onClick={() => { lastFrameRate.current = 30; onChange(defaultEncodingOptions); }}><RotateCcw size={14} aria-hidden="true" />{t("Reset options")}</Button></div>
  </fieldset>;
}
