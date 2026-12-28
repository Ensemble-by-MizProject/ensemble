import { useI18n } from "../../i18n";
import { Icon } from "../ui/Icon";

export function isLocalHost(host: string) {
  return host === "localhost" || host === "127.0.0.1";
}

export function LocalServiceWarning({ hosts }: { hosts: string[] }) {
  const { t } = useI18n();
  if (!hosts.some(isLocalHost)) return null;
  return (
    <div className="security-review-inline-warn" role="note">
      <Icon name="warning" size={18} />
      <span>
        <strong>{t("pluginModal.localWarn.title")}</strong> {t("pluginModal.localWarn.body")}
      </span>
    </div>
  );
}
