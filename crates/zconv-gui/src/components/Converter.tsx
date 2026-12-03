import { useI18n } from "../lib/i18n";
import { useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Settings, Upload, X } from "lucide-react";
import { Button } from "../../components/ui/button";
import { NativeSelect, NativeSelectOption } from "../../components/ui/native-select";

import EncodingSettings from "./EncodingSettings";
import FilePreview from "./FilePreview";
import SameFormatNotice from "./SameFormatNotice";
import { resolutionProfiles, resolveEncodingOptions } from "../lib/settings";
import { formats, useQueue, type EncodingOptions } from "./ConversionContext";
export function FormatOptions() {
    return <>{formats.map(format => <NativeSelectOption key={format} value={format}>.{format}</NativeSelectOption>)}</>;
}
function describeOptions(options: EncodingOptions, t: ReturnType<typeof useI18n>["t"]) {
    const profile = resolutionProfiles.find(profile => profile.id === options.resolution) ?? resolutionProfiles[0];
    return [t(profile.label), options.frameRate ? t("{value} fps", { value: options.frameRate }) : t("Original frame rate")].join(" · ");
}
const audioFormats = ["mp3", "wav", "flac", "ogg", "aac"];
export default function Converter() {
    const { t } = useI18n();
    const { files, setFiles, format, setFormat, addFiles, addPaths, running, encodingOptions, setEncodingOptions } = useQueue();
    const input = useRef<HTMLInputElement>(null);
    const [pickerError, setPickerError] = useState("");
    const [picking, setPicking] = useState(false);
    const [editingFileId, setEditingFileId] = useState<string | null>(null);
    const displayedFormat = files[0]?.format ?? format;
    const fileOptions = files.map(file => resolveEncodingOptions(file.encodingOptions ?? encodingOptions, file.dimensions));
    const displayedOptions = fileOptions[0] ?? encodingOptions;
    const mixedFormats = files.some(file => file.format !== displayedFormat);
    const mixedFields = (Object.keys(displayedOptions) as (keyof EncodingOptions)[])
        .filter(key => fileOptions.some(options => options[key] !== displayedOptions[key]));
    function applyGlobalOptions(patch: Partial<EncodingOptions>) {
        setEncodingOptions(current => ({ ...current, ...patch }));
        setFiles(current => current.map(file => ({
            ...file,
            encodingOptions: { ...(file.encodingOptions ?? encodingOptions), ...patch },
        })));
    }
    function applyFileOptions(id: string, patch: Partial<EncodingOptions>) {
        setFiles(current => current.map(file => file.id === id ? {
            ...file,
            encodingOptions: { ...(file.encodingOptions ?? encodingOptions), ...patch },
        } : file));
    }
    async function selectFiles() {
        if (picking || running)
            return;
        if (!isTauri()) {
            input.current?.click();
            return;
        }
        setPicking(true);
        setPickerError("");
        try {
            const paths = await open({ multiple: true, directory: false, title: t("Select files to convert") });
            if (paths)
                addPaths(Array.isArray(paths) ? paths : [paths]);
        }
        catch (reason) {
            setPickerError(`${t("Could not open the file picker")}: ${String(reason)}`);
        }
        finally {
            setPicking(false);
        }
    }
    return (<>
      <input ref={input} type="file" multiple className="file-input" aria-label={t("Select files to convert")} onChange={event => { addFiles(event.target.files); event.target.value = ""; }}/>
      <div className={`drop-zone${files.length === 0 ? " empty" : ""}`} role="button" tabIndex={0} aria-label={t("Add files to convert")} onClick={() => void selectFiles()} onKeyDown={event => { if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        void selectFiles();
    } }}>
        <Upload size={56} strokeWidth={1.4} aria-hidden="true"/>
        <span>{t("Drag & drop files, or click to select")}</span>
      </div>
      {pickerError && <p role="alert" className="notice">{pickerError}</p>}
      {files.length > 0 && <section className="file-panel" aria-label={t("Conversion files")}>
        <div className="panel-heading">
          <h2>{t("Files: {count}", { count: files.length })}</h2>
          <NativeSelect aria-label={t("Select output format for all files")} disabled={running} value={mixedFormats ? "" : displayedFormat} onChange={event => {
                const next = event.target.value;
                setFormat(next);
                setFiles(current => current.map(file => ({ ...file, format: next })));
            }}>
            <NativeSelectOption value="" disabled>{t(mixedFormats ? "Mixed output formats" : "Select output format")}</NativeSelectOption>
            <FormatOptions />
          </NativeSelect>
        </div>
        <section className="global-encoding" aria-label={t("Conversion options for all files")}>
          <EncodingSettings options={displayedOptions} disabled={running} onChange={applyGlobalOptions} mixedFields={mixedFields} audioOnly={files.every(file => audioFormats.includes(file.format))} sources={files.filter(file => !audioFormats.includes(file.format)).map(file => file.dimensions)} />
        </section>
        <ul className="file-list">
          {files.map(file => (<li className="file-entry" key={file.id}>
              <div className="file-entry-heading">
                <FilePreview file={file}/>
                <div className="file-details">
                  <strong title={file.name}>{file.name}</strong>
                  <small>{file.dimensions && <>{file.dimensions.width} × {file.dimensions.height} · </>}{describeOptions(resolveEncodingOptions(file.encodingOptions ?? encodingOptions, file.dimensions), t)}</small>
                </div>
                <div className="file-entry-actions">
                  <div className="file-format-select">
                  <NativeSelect disabled={running} aria-label={t("Output format for {name}", { name: file.name })} value={file.format} onChange={event => {
                    const next = event.target.value;
                    setFiles(current => current.map(item => item.id === file.id ? { ...item, format: next } : item));
                }}>
                    <NativeSelectOption value="" disabled>{t("Select")}</NativeSelectOption>
                    <FormatOptions />
                  </NativeSelect>
                  <SameFormatNotice filename={file.name} format={file.format} />
                  </div>
                  {files.length > 1 && <Button variant="outline" size="icon" aria-label={t("Conversion settings for {name}", { name: file.name })} aria-expanded={editingFileId === file.id} aria-controls={`encoding-${file.id}`} onClick={() => setEditingFileId(current => current === file.id ? null : file.id)}>
                    <Settings size={16}/>
                  </Button>}
                  <Button disabled={running} variant="ghost" size="icon-sm" className="icon-button" aria-label={t("Remove {name}", { name: file.name })} onClick={() => setFiles(current => current.filter(item => item.id !== file.id))}>
                    <X size={17}/>
                  </Button>
                </div>
              </div>
              <div className="file-encoding" id={`encoding-${file.id}`} hidden={files.length < 2 || editingFileId !== file.id}>
                {files.length > 1 && editingFileId === file.id && (<EncodingSettings options={resolveEncodingOptions(file.encodingOptions ?? encodingOptions, file.dimensions)} disabled={running} audioOnly={audioFormats.includes(file.format)} sources={[file.dimensions]} onChange={patch => applyFileOptions(file.id, patch)}/>)}
              </div>
            </li>))}
        </ul>
        <div className="panel-footer">
          <Button disabled={running} variant="ghost" size="sm" onClick={() => setFiles([])}>{t("Clear all")}</Button>
        </div>
      </section>}
    </>);
}
