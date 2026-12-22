import { Dialog } from "@base-ui/react/dialog";
import { Button } from "../../components/ui/button";
import { useI18n } from "../lib/i18n";

export type ConversionDiagnostic = {
  message: string;
  filename?: string;
  preview?: string;
};

export default function ConversionErrors({ entries }: { entries: ConversionDiagnostic[] }) {
  const { t } = useI18n();
  const first = entries[0];
  if (!first) return null;

  const preview = (first.preview ?? first.message).trim().split(/\r?\n/, 1)[0];
  return <Dialog.Root>
    <div className="conversion-error-summary">
      <p className="conversion-error-preview" role="alert">
        <span className="conversion-error-first" title={preview}>{t(preview)}</span>
        {entries.length > 1 && <span className="conversion-error-more">{t("and {count} more...", { count: entries.length - 1 })}</span>}
      </p>
      <Dialog.Trigger render={<Button type="button" variant="outline" size="sm" />}>{t("View logs")}</Dialog.Trigger>
    </div>
    <Dialog.Portal>
      <Dialog.Backdrop className="conversion-logs-backdrop" />
      <Dialog.Popup className="conversion-logs-dialog dark">
        <header className="conversion-logs-heading">
          <Dialog.Title>{t("Conversion logs")}</Dialog.Title>
          <Dialog.Close render={<Button type="button" variant="outline" size="sm" />}>{t("Close")}</Dialog.Close>
        </header>
        <ol className="conversion-logs-entries" aria-label={t("Conversion errors")} tabIndex={0}>
          {entries.map((entry, index) => <li key={index}>
            {entry.filename && <strong>{entry.filename}</strong>}
            <pre>{entry.message}</pre>
          </li>)}
        </ol>
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
