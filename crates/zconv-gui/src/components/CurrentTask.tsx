import { Briefcase } from "lucide-react";
import { useNavigate } from "react-router";
import { Card, CardContent } from "../../components/ui/card";
import { Tooltip, TooltipContent, TooltipTrigger } from "../../components/ui/tooltip";
import RadialProgress from "./RadialProgress";
import { useConversion } from "./ConversionContext";
import { useI18n } from "../lib/i18n";

export default function CurrentTask() {
  const { t } = useI18n();
  const { running, paused, stopping, progress } = useConversion();
  const navigate = useNavigate();
  const working = running && !paused && !stopping;
  const status = t(stopping ? "Stopping…" : paused ? "Paused" : running ? "Converting" : "Idle");
  const details = progress ? t("{completed}/{total} completed", { completed: progress.completed, total: progress.total }) : "";
  return <div className="sidebar-task"><Tooltip><TooltipTrigger render={<button type="button" className="task-trigger" onClick={() => navigate("/tasks")} aria-label={`${t("Open Tasks queue")}. ${status}. ${details}`} />}>
    <Card className={`task-card${working ? " working" : ""}`}><CardContent className="task-card-content"><div className="task-card-heading">{running ? <RadialProgress value={progress?.overallProgress ?? null} spinning={working} /> : <Briefcase size={18} aria-hidden="true" />}<strong>{status}</strong></div>{running && progress && <span className="task-summary">{details}</span>}</CardContent></Card>
  </TooltipTrigger><TooltipContent side="right" className="task-tooltip">{running && progress ? progress.filename : t("Open Tasks queue")}</TooltipContent></Tooltip></div>;
}
