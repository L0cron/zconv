import { useState } from "react";
import { Pause, Play, Square, FolderOpen } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Button } from "../../components/ui/button";
import { Progress } from "../../components/ui/progress";
import { useConversion } from "./ConversionContext";
import Disclosure from "./Disclosure";
import { useI18n } from "../lib/i18n";

function timeLeft(seconds: number | null, calculating: string) {
  if (seconds === null || !Number.isFinite(seconds)) return calculating;
  const total = Math.max(0, Math.ceil(seconds));
  const hours = Math.floor(total / 3600);
  const pad = (value: number) => value.toString().padStart(2, "0");
  return `${hours ? `${pad(hours)}:` : ""}${pad(Math.floor(total % 3600 / 60))}:${pad(total % 60)}`;
}

export default function ConversionFooter() {
  const { t } = useI18n();
  const [folderError, setFolderError] = useState("");
  const { files, running, paused, stopped, stopping, progress, outputs, conversionError, historyError, controlError, controlBusy, waitingForDimensions, startConversion, togglePause, stopConversion } = useConversion();
  const readyCount = files.filter(file => file.format).length;
  const selectionNote = waitingForDimensions ? t("Reading video dimensions…")
    : readyCount === 0 ? t("Choose an output format to convert.")
    : readyCount < files.length ? t("{ready} of {total} files ready. Files without a format will be skipped.", { ready: readyCount, total: files.length })
    : "";
  const completed = outputs.length > 0 && !running && !stopped && !conversionError;
  const fraction = completed ? 1 : progress?.overallProgress ?? null;
  const status = t(stopping ? "Stopping…" : paused ? "Paused" : stopped ? "Stopped" : completed ? "Complete" : "Converting");
  const active = progress?.tasks?.filter(task => task.status === "running" || task.status === "preparing").length ?? (running ? 1 : 0);
  const savedOutputs = progress?.tasks?.flatMap(task => task.output ? [task.output] : []) ?? outputs;
  if (!files.length && !running) return null;
  async function reveal(path: string) {
    setFolderError("");
    try { await revealItemInDir(path); } catch (reason) { setFolderError(`${t("Could not open the output folder")}: ${String(reason)}`); }
  }
  return <div className="conversion-footer">
    {conversionError && <p className="conversion-error" role="alert">{t("Conversion error")}: {t(conversionError)}</p>}
    {historyError && <p className="conversion-error" role="alert">{t("Could not save the conversion history")}: {historyError}</p>}
    {controlError && <p className="conversion-error" role="alert">{t("Control error")}: {controlError}</p>}
    {progress && <section className={`conversion-status${paused || stopped ? " is-paused" : ""}`} aria-label={t("Conversion progress")}>
      <div className="progress-heading">
        <div className="progress-files"><span className="progress-caption">{t("Completed files")}</span><strong>{progress.completed}/{progress.total}</strong></div>
        <div className="current-file"><span title={progress.filename}>{running && active > 1 ? t("Active files: {count}", { count: active }) : progress.filename}</span></div>
        <div className="progress-time"><span className="progress-caption">{t("Time left")}</span><strong>{paused ? t("Paused") : stopped || conversionError ? "—" : timeLeft(completed ? 0 : progress.etaSeconds, t("Calculating…"))}</strong></div>
      </div>
      <Progress className={`conversion-overall-progress${paused || stopped ? " inactive" : ""}`} aria-label={t("Overall conversion progress")} value={fraction === null ? null : fraction * 100} />
      <div className="progress-bottom"><span role="status">{conversionError && !running ? t("Failed") : status}{fraction !== null ? ` · ${Math.round(fraction * 100)}%` : ""}</span>{running && <div className="conversion-controls">
        <Button variant="outline" size="sm" disabled={controlBusy || stopping} onClick={() => void togglePause()}>{paused ? <Play size={14} /> : <Pause size={14} />}{t(paused ? "Resume" : "Pause")}</Button>
        <Button variant="outline" size="sm" disabled={stopping} onClick={() => void stopConversion()}><Square size={13} />{t("Stop")}</Button>
      </div>}</div>
    </section>}
    {!running && <div className="convert-actions"><span className="selection-note" role="status">{selectionNote}</span>
      <Button className="convert-button" size="lg" disabled={readyCount === 0 || waitingForDimensions} onClick={() => void startConversion()}><Play size={16} />{t(progress ? "Convert again" : "Convert")}</Button>
    </div>}
    {stopped && <p className="output-note">{t("Stopped. {count} file(s) saved; unfinished outputs were removed.", { count: outputs.length })}</p>}
    {conversionError && outputs.length > 0 && <p className="output-note">{t("{count} file(s) saved before the error.", { count: outputs.length })}</p>}
    {savedOutputs.length > 0 && <Disclosure className="saved-outputs" label={`${t("Saved files")} (${savedOutputs.length})`}><ul>{savedOutputs.map(path => <li key={path}><span title={path}>{path.split(/[\\/]/).pop()}</span><Button variant="ghost" size="sm" onClick={() => void reveal(path)} title={path}><FolderOpen size={15} />{t("Show in folder")}</Button></li>)}</ul></Disclosure>}
    {folderError && <p role="alert" className="conversion-error">{folderError}</p>}
  </div>;
}
