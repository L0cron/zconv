import { useI18n } from "../lib/i18n";
import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AlertDialog, AlertDialogContent, AlertDialogTitle, AlertDialogDescription, AlertDialogHeader, AlertDialogFooter, AlertDialogCancel, AlertDialogAction } from "../../components/ui/alert-dialog";
type CloseIntent = "hide" | "quit";
export default function CloseConfirmation() {
    const { t } = useI18n();
    const [intent, setIntent] = useState<CloseIntent | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState("");
    useEffect(() => {
        if (!isTauri())
            return;
        let disposed = false;
        let unlisten: (() => void) | undefined;
        listen<CloseIntent>("confirm-close", event => {
            if (!disposed) {
                setIntent(event.payload);
                setError("");
            }
        }).then(stop => { if (disposed)
            stop();
        else
            unlisten = stop; }).catch(reason => setError(String(reason)));
        return () => { disposed = true; unlisten?.(); };
    }, []);
    async function confirm() {
        setBusy(true);
        try {
            await invoke(intent === "quit" ? "quit_app" : "hide_to_tray");
            setIntent(null);
        }
        catch (reason) {
            setError(String(reason));
        }
        finally {
            setBusy(false);
        }
    }
    return (<AlertDialog open={intent !== null} onOpenChange={open => { if (!open && !busy)
        setIntent(null); }}>
      <AlertDialogContent>
        <AlertDialogHeader><AlertDialogTitle>{t("Are you sure?")}</AlertDialogTitle><AlertDialogDescription>{t("Current task is not completed.")}{" "}{t(intent === "quit" ? "Quitting will stop conversion and remove the unfinished output." : "Conversion will continue while zconv is in the tray.")}</AlertDialogDescription></AlertDialogHeader>
        {error && <p className="text-sm text-destructive" role="alert">{error}</p>}
        <AlertDialogFooter><AlertDialogCancel disabled={busy}>{t("Keep open")}</AlertDialogCancel><AlertDialogAction className="close-confirmation-action" disabled={busy} onClick={() => void confirm()}>{t(intent === "quit" ? "Quit and stop" : "Hide to tray")}</AlertDialogAction></AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>);
}
