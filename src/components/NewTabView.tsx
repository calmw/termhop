import { useMemo, useState } from "react";
import { useI18n } from "../i18n";
import type { Host } from "../types";
import { HostMark } from "./HostsView";

type Props = {
  hosts: Host[];
  onOpenLocal: () => void;
  onConnect: (host: Host) => void;
};

export function NewTabView({ hosts, onOpenLocal, onConnect }: Props) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const recent = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return hosts.filter((host) => {
      if (!needle) return true;
      return `${host.label} ${host.hostname} ${host.username}`.toLowerCase().includes(needle);
    });
  }, [hosts, query]);

  return (
    <div className="launcher">
      <div className="launcher-card">
        <input
          autoFocus
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder={t("new.search")}
        />
        <button type="button" className="solid wide" onClick={onOpenLocal}>
          {t("new.local")}
        </button>
        <div className="recent-head">
          <strong>{t("new.recent")}</strong>
        </div>
        <ul className="recent-list">
          {recent.map((host) => (
            <li key={host.id}>
              <button type="button" onClick={() => onConnect(host)}>
                <HostMark color={host.color} />
                <span>{host.label}</span>
                <em>{host.groupName}</em>
              </button>
            </li>
          ))}
          {recent.length === 0 && <li className="empty-copy">{t("new.empty")}</li>}
        </ul>
      </div>
    </div>
  );
}
