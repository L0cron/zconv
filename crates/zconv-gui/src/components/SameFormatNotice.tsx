import { CircleAlert } from "lucide-react";
import { Tooltip, TooltipContent, TooltipTrigger } from "../../components/ui/tooltip";
import { useI18n } from "../lib/i18n";

export default function SameFormatNotice({ filename, format }: { filename: string; format: string }) {
  const { t } = useI18n();
  const name = filename.split(/[\\/]/).pop() ?? filename;
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || !format || name.slice(dot + 1).toLowerCase() !== format.toLowerCase()) return null;

  return <Tooltip>
    <TooltipTrigger render={<button type="button" className="same-format-notice" aria-label={t("Same extension for {name}: media will be re-encoded", { name })} />}>
      <CircleAlert size={14} strokeWidth={1.8} aria-hidden="true" />
    </TooltipTrigger>
    <TooltipContent className="same-format-tooltip">{t("The input and output extensions are the same. The file will still be re-encoded: this takes time and may change its size and quality.")}</TooltipContent>
  </Tooltip>;
}
