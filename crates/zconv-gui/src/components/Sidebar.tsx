import { ArrowLeftRight, Settings, ListTodo } from "lucide-react";
import CurrentTask from "./CurrentTask";
import { NavLink } from "react-router";
import { useI18n } from "../lib/i18n";

export default function Sidebar() {
  const { t } = useI18n();
  return <aside className="sidebar">
    <div className="brand"><span className="brand-icon"><ArrowLeftRight size={20} /></span>zconv<span className="brand-dot">.</span></div>
    <nav aria-label={t("Main navigation")}>
      <NavLink to="/" end className={({ isActive }) => `nav-item${isActive ? " active" : ""}`} title={t("Converter")}><ArrowLeftRight size={18} /><span>{t("Converter")}</span></NavLink>
      <NavLink to="/tasks" className={({ isActive }) => `nav-item${isActive ? " active" : ""}`} title={t("Tasks queue")}><ListTodo size={18} /><span>{t("Tasks queue")}</span></NavLink>
      <NavLink to="/settings" className={({ isActive }) => `nav-item${isActive ? " active" : ""}`} title={t("Settings")}><Settings size={18} /><span>{t("Settings")}</span></NavLink>
    </nav>
    <CurrentTask />
  </aside>;
}
