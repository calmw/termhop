import { useEffect, useState } from "react";
import { explain, listDir } from "../api";
import { localizeError, useI18n } from "../i18n";
import type { DirListing, Host } from "../types";
import { HostMark } from "./HostsView";

type Props = {
  hosts: Host[];
  onConnect: (host: Host) => void;
};

export function SftpView({ hosts, onConnect }: Props) {
  const { locale, t } = useI18n();
  const [listing, setListing] = useState<DirListing | null>(null);
  const [error, setError] = useState("");
  const [picked, setPicked] = useState<string | null>(null);

  async function open(path?: string) {
    setError("");
    try {
      setListing(await listDir(path));
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  useEffect(() => {
    void open();
  }, []);

  const crumbs = listing ? listing.path.split("/").filter(Boolean) : [];

  return (
    <div className="sftp">
      <section className="sftp-local">
        <header>
          <strong>{t("sftp.local")}</strong>
          <div className="crumbs">
            <button type="button" disabled={!listing?.parent} onClick={() => listing?.parent && open(listing.parent)}>
              {t("sftp.up")}
            </button>
            <span>/</span>
            {crumbs.map((crumb, index) => {
              const path = `/${crumbs.slice(0, index + 1).join("/")}`;
              return (
                <button key={path} type="button" onClick={() => open(path)}>
                  {crumb}
                </button>
              );
            })}
          </div>
        </header>
        {error && <p className="form-error">{error}</p>}
        <div className="file-table">
          <div className="file-row head">
            <span>{t("sftp.name")}</span>
            <span>{t("sftp.modified")}</span>
            <span>{t("sftp.size")}</span>
            <span>{t("sftp.kind")}</span>
          </div>
          {listing?.entries.map((entry) => (
            <button
              key={entry.path}
              type="button"
              className="file-row"
              onDoubleClick={() => entry.kind === "folder" && open(entry.path)}
            >
              <span>{entry.kind === "folder" ? `📁 ${entry.name}` : entry.name}</span>
              <span>{entry.modified}</span>
              <span>{entry.kind === "folder" ? "—" : formatSize(entry.size)}</span>
              <span>{entry.kind === "folder" ? t("sftp.folder") : t("sftp.file")}</span>
            </button>
          ))}
        </div>
      </section>
      <section className="sftp-remote">
        <h2>{t("sftp.connectTitle")}</h2>
        <p>{t("sftp.connectCopy")}</p>
        <ul>
          {hosts.map((host) => (
            <li key={host.id}>
              <button type="button" className={picked === host.id ? "remote-host selected" : "remote-host"} onClick={() => setPicked(host.id)}>
                <HostMark color={host.color} />
                <span>
                  <strong>{host.label}</strong>
                  <em>{host.username}@{host.hostname}</em>
                </span>
              </button>
            </li>
          ))}
        </ul>
        <button
          type="button"
          className="solid"
          disabled={!picked}
          onClick={() => {
            const host = hosts.find((item) => item.id === picked);
            if (host) onConnect(host);
          }}
        >
          {t("sftp.connect")}
        </button>
      </section>
    </div>
  );
}

function formatSize(size: number) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / 1024 / 1024).toFixed(1)} MB`;
}
