import { useI18n } from "../lib/i18n";
import Converter from "../components/Converter";

export default function Index() {
  const { t } = useI18n();
  return <section className="page converter-page" aria-label={t("Converter")}><Converter /></section>;
}
