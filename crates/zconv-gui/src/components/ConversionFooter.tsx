import { useState } from "react";
import { useLocation } from "react-router";
import { Pause, Play, Square, FolderOpen } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Button } from "../../components/ui/button";
import { Progress } from "../../components/ui/progress";
import { lacksRequiredAudio, useConversion } from "./ConversionContext";
import Disclosure from "./Disclosure";
import ConversionErrors, { type ConversionDiagnostic } from "./ConversionErrors";
import { useI18n } from "../lib/i18n";

function timeLeft(seconds: number) {
  const total = Math.max(0, Math.ceil(seconds));
  const hours = Math.floor(total / 3600);
  const pad = (value: number) => value.toString().padStart(2, "0");
  return `${hours ? `${pad(hours)}:` : ""}${pad(Math.floor(total % 3600 / 60))}:${pad(total % 60)}`;
}

export default function ConversionFooter() {
  const { t } = useI18n();
  const [folderError, setFolderError] = useState("");
  const { pathname } = useLocation();
  const { files, batchFiles, running, paused, stopped, stopping, progress, outputs, conversionError, historyError, controlError, controlBusy, waitingForMedia, choosingDestination, destinationError, startConversion, togglePause, stopConversion } = useConversion();
  const silentCount = files.filter(lacksRequiredAudio).length;
  const readyCount = files.filter(file => file.format).length - silentCount;
  const selectionNote = choosingDestination ? t("Choosing where to save…")
    : waitingForMedia ? t("Reading media details…")
    : readyCount === 0 && files.every(file => file.media?.hasAudio === false) ? t("These files have no audio. Choose a video format.")
    : silentCount > 0 ? t("Ready: {ready} of {total}. Files without audio to skip: {count}.", { ready: readyCount, total: files.length, count: silentCount })
    : readyCount === 0 ? t("Choose an output format to convert.")
    : readyCount < files.length ? t("{ready} of {total} files ready. Files without a format will be skipped.", { ready: readyCount, total: files.length })
    : "";
  const diagnostics: ConversionDiagnostic[] = progress?.tasks?.flatMap((task, index) => {
    if (!task.error) return [];
    const file = batchFiles[index];
    const prefix = file?.path ? `${file.path}: ` : "";
    const preview = task.error.startsWith(prefix) ? task.error.slice(prefix.length) : task.error;
    return [{ filename: file?.name, message: task.error, preview }];
  }) ?? [];
  if (!diagnostics.length && conversionError) diagnostics.push({ message: t(conversionError) });
  if (destinationError) diagnostics.push({ message: destinationError });
  if (controlError) diagnostics.push({ message: `${t("Control error")}: ${controlError}` });
  if (historyError) diagnostics.push({ message: `${t("Could not save the conversion history")}: ${historyError}` });
  if (folderError) diagnostics.push({ message: folderError });
  const completed = outputs.length > 0 && !running && !stopped && !conversionError;
  const eta = completed ? 0 : progress?.etaSeconds ?? null;
  const showEta = eta !== null && Number.isFinite(eta) && !paused && !stopped && !stopping && !conversionError;
  const fraction = completed ? 1 : progress?.overallProgress ?? null;
  const status = t(stopping ? "Stopping…" : paused ? "Paused" : stopped ? "Stopped" : completed ? "Complete" : "Converting");
  const active = progress?.tasks?.filter(task => task.status === "running" || task.status === "preparing").length ?? (running ? 1 : 0);
  const savedOutputs = progress?.tasks?.flatMap(task => task.output ? [task.output] : []) ?? outputs;
  if (!running && (!files.length || pathname === "/settings")) return null;
  async function reveal(path: string) {
    setFolderError("");
    try { await revealItemInDir(path); } catch (reason) { setFolderError(`${t("Could not open the output folder")}: ${String(reason)}`); }
  }
  return <div className="conversion-footer">
    <ConversionErrors entries={diagnostics} />
    {progress && <section className={`conversion-status${paused || stopped ? " is-paused" : ""}`} aria-label={t("Conversion progress")}>
      <div className="progress-heading">
        <div className="progress-files"><span className="progress-caption">{t("Completed files")}</span><strong>{progress.completed}/{progress.total}</strong></div>
        <div className="current-file"><span title={progress.filename}>{running && active > 1 ? t("Active files: {count}", { count: active }) : progress.filename}</span></div>
        <div className={`progress-time${showEta ? "" : " progress-time-hidden"}`}>
          <span className="progress-caption">{t("Time left")}</span>
          <strong>{showEta ? timeLeft(eta) : "00:00"}</strong>
        </div>
      </div>
      <Progress className={`conversion-overall-progress${paused || !running ? " inactive" : ""}`} aria-label={t("Overall conversion progress")} value={fraction === null ? null : fraction * 100} />
      <div className="progress-bottom"><span role="status">{conversionError && !running ? t("Failed") : status}{fraction !== null ? ` · ${Math.round(fraction * 100)}%` : ""}</span>{running && <div className="conversion-controls">
        <Button variant="outline" size="sm" disabled={controlBusy || stopping} onClick={() => void togglePause()}>{paused ? <Play size={14} /> : <Pause size={14} />}{t(paused ? "Resume" : "Pause")}</Button>
        <Button variant="outline" size="sm" disabled={stopping} onClick={() => void stopConversion()}><Square size={13} />{t("Stop")}</Button>
      </div>}</div>
    </section>}
    {!running && <div className="convert-actions"><span className="selection-note" role="status">{selectionNote}</span>
      <Button className="convert-button" size="lg" disabled={readyCount === 0 || waitingForMedia || choosingDestination} onClick={() => void startConversion()}><Play size={16} />{t(progress ? "Convert again" : "Convert")}</Button>
    </div>}
    {stopped && <p className="output-note">{t("Stopped. {count} file(s) saved; unfinished outputs were removed.", { count: outputs.length })}</p>}
    {conversionError && outputs.length > 0 && <p className="output-note">{t("{count} file(s) saved before the error.", { count: outputs.length })}</p>}
    {savedOutputs.length > 0 && <Disclosure className="saved-outputs" label={`${t("Saved files")} (${savedOutputs.length})`}><ul>{savedOutputs.map(path => <li key={path}><span title={path}>{path.split(/[\\/]/).pop()}</span><Button variant="ghost" size="sm" onClick={() => void reveal(path)} title={path}><FolderOpen size={15} />{t("Show in folder")}</Button></li>)}</ul></Disclosure>}
  </div>;
}
