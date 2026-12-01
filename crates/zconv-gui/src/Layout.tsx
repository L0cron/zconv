import { BrowserRouter, Route, Routes } from "react-router";
import Index from "./pages/Index";
import Tasks from "./pages/Tasks";
import CloseConfirmation from "./components/CloseConfirmation";
import { TooltipProvider } from "../components/ui/tooltip";
import Settings from "./pages/Settings";
import { ConversionProvider } from "./components/ConversionContext";
import Sidebar from "./components/Sidebar";
import ConversionFooter from "./components/ConversionFooter";
import { I18nProvider, useI18n } from "./lib/i18n";
import "./workspace.css";

function Layout() { return <I18nProvider><AppLayout /></I18nProvider>; }

function AppLayout() {
  const { t } = useI18n();
  return (
    <BrowserRouter>
      <ConversionProvider>
      <TooltipProvider delay={350}>
      <div className="workspace dark">
        <Sidebar />
        <main className="page-content">
          <div className="route-content"><Routes>
            <Route path="/" element={<Index />} />
            <Route path="/tasks" element={<Tasks />} />
            <Route path="/settings" element={<Settings />} />
            <Route path="*" element={<section className="page"><h1>{t("Page not found")}</h1><p>{t("Choose a page from the sidebar.")}</p></section>} />
          </Routes></div>
          <div className="workspace-footer"><ConversionFooter /></div>
        </main>
      </div>
      <CloseConfirmation />
      </TooltipProvider>
      </ConversionProvider>
    </BrowserRouter>
  );
}

export default Layout;
