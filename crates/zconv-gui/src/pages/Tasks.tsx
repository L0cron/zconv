import { isTauri } from "@tauri-apps/api/core";
import ConversionHistory from "../components/ConversionHistory";
import { NavLink } from "react-router";
import { CircleAlert, CircleCheck, CirclePause, CircleStop, Clock, ListTodo } from "lucide-react";
import FilePreview from "../components/FilePreview";
import RadialProgress from "../components/RadialProgress";
import { taskStatus } from "../lib/task-status";
import { useConversion } from "../components/ConversionContext";
import { useI18n } from "../lib/i18n";

export default function Tasks() {
  const { t } = useI18n();
  const { files, batchFiles, running, paused, stopped, progress, outputs, conversionError } = useConversion();
  const queue = progress ? batchFiles : files;
  return <section className="page tasks-page">
    <header className="tasks-header"><div><h1>{t("Tasks queue")}</h1><p>{t("Files: {count}", { count: queue.length })}</p></div></header>
    {queue.length > 0 ? <ul className="task-queue">{queue.map((file, index) => {
      const state = taskStatus(index, file.format, { progress, outputs, running, stopped, conversionError, paused });
      const Icon = state === "Completed" ? CircleCheck : state === "Failed" || state === "Choose format" ? CircleAlert : state === "Paused" ? CirclePause : state === "Stopped" ? CircleStop : Clock;
      const task = progress?.tasks?.[index];
      const fraction = task?.progress ?? (index === (progress?.current ?? 0) - 1 ? progress?.fileProgress ?? null : null);
      const label = state === "Converting" && fraction !== null ? t("Converting, {percent}%", { percent: Math.round(fraction * 100) }) : t(state);
      return <li key={file.id}>
        <FilePreview file={file} /><div className="queue-file"><strong title={file.name}>{file.name}</strong><span>{file.format ? `.${file.format}` : t("No output format")}</span>{task?.error && <small className="conversion-error">{task.error}</small>}</div>
        <span className="queue-state-text">{label}</span><span className="queue-status" data-status={state} role="img" aria-label={label} title={label}>{state === "Converting" || state === "Preparing" ? <RadialProgress value={fraction} spinning /> : <Icon size={20} aria-hidden="true" />}</span>
      </li>;
    })}</ul> : <div className="queue-empty"><ListTodo size={30} /><p>{t("No files in the queue.")}</p><NavLink to="/">{t("Add files to get started")}</NavLink></div>}
    {isTauri() && <ConversionHistory running={running} />}
  </section>;
}
