import { useEffect, useState } from "react";
import {
  explain,
  forwardsDelete,
  forwardsList,
  forwardsSave,
  forwardsStart,
  forwardsStop,
  serialList,
  snippetsDelete,
  snippetsList,
  snippetsSave,
  vaultLock,
  vaultSetup,
  vaultStatus,
  vaultTouchEnable,
  vaultTouchUnlock,
  vaultUnlock,
} from "../api";
import { localizeError, useI18n } from "../i18n";
import type { ForwardRule, Host, SerialDevice, Snippet, VaultStatus } from "../types";

export function VaultPanel({ onChanged }: { onChanged: () => void }) {
  const { locale, t } = useI18n();
  const [status, setStatus] = useState<VaultStatus | null>(null);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");

  async function refresh() {
    setStatus(await vaultStatus().catch(() => null));
  }

  useEffect(() => {
    void refresh();
  }, []);

  async function run(action: () => Promise<void>) {
    setError("");
    try {
      await action();
      setPassword("");
      setConfirm("");
      await refresh();
      onChanged();
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  return (
    <div className="tool-card">
      <strong>{t("vault.title")}</strong>
      <p className="form-note">{status?.configured ? (status.unlocked ? t("vault.unlocked") : t("vault.locked")) : t("vault.unset")}</p>
      <p className="form-note">{t("vault.note")}</p>
      {!status?.configured && (
        <div className="tool-form">
          <input type="password" value={password} placeholder={t("vault.password")} onChange={(event) => setPassword(event.target.value)} />
          <input type="password" value={confirm} placeholder={t("vault.confirm")} onChange={(event) => setConfirm(event.target.value)} />
          <button type="button" className="solid" onClick={() => run(() => vaultSetup(password, confirm))}>
            {t("vault.setup")}
          </button>
        </div>
      )}
      {status?.configured && !status.unlocked && (
        <div className="tool-form">
          <input type="password" value={password} placeholder={t("vault.password")} onChange={(event) => setPassword(event.target.value)} />
          <button type="button" className="solid" onClick={() => run(() => vaultUnlock(password))}>
            {t("vault.unlock")}
          </button>
          <button type="button" className="ghost" onClick={() => run(() => vaultTouchUnlock())}>
            {t("vault.touch")}
          </button>
        </div>
      )}
      {status?.unlocked && (
        <div className="library-tools">
          <button type="button" className="ghost" onClick={() => run(() => vaultLock())}>
            {t("vault.lock")}
          </button>
          <button type="button" className="ghost" onClick={() => run(() => vaultTouchEnable())}>
            {t("vault.touchOn")}
          </button>
        </div>
      )}
      {error && <p className="form-error">{error}</p>}
    </div>
  );
}

export function ForwardPanel({ hosts }: { hosts: Host[] }) {
  const { locale, t } = useI18n();
  const [rows, setRows] = useState<ForwardRule[]>([]);
  const [hostId, setHostId] = useState(hosts[0]?.id ?? "");
  const [kind, setKind] = useState<ForwardRule["kind"]>("local");
  const [bindPort, setBindPort] = useState(8080);
  const [targetHost, setTargetHost] = useState("127.0.0.1");
  const [targetPort, setTargetPort] = useState(80);
  const [error, setError] = useState("");

  async function refresh() {
    setRows(await forwardsList().catch(() => []));
  }

  useEffect(() => {
    void refresh();
  }, []);

  async function add() {
    setError("");
    try {
      await forwardsSave({ hostId, label: "", kind, bindPort, targetHost, targetPort });
      await refresh();
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  return (
    <div className="plain-page">
      <h2>{t("forward.title")}</h2>
      <p className="form-note">{t("forward.text")}</p>
      <div className="tool-form">
        <select value={hostId} onChange={(event) => setHostId(event.target.value)} aria-label={t("forward.host")}>
          {hosts.map((host) => (
            <option key={host.id} value={host.id}>
              {host.label}
            </option>
          ))}
        </select>
        <select value={kind} onChange={(event) => setKind(event.target.value as ForwardRule["kind"])}>
          <option value="local">{t("forward.local")}</option>
          <option value="remote">{t("forward.remote")}</option>
          <option value="dynamic">{t("forward.dynamic")}</option>
        </select>
        <input type="number" value={bindPort} aria-label={t("forward.bind")} onChange={(event) => setBindPort(Number(event.target.value))} />
        {kind !== "dynamic" && (
          <>
            <input value={targetHost} aria-label={t("forward.targetHost")} onChange={(event) => setTargetHost(event.target.value)} />
            <input type="number" value={targetPort} aria-label={t("forward.targetPort")} onChange={(event) => setTargetPort(Number(event.target.value))} />
          </>
        )}
        <button type="button" className="solid" disabled={!hostId} onClick={add}>
          {t("forward.add")}
        </button>
      </div>
      {error && <p className="form-error">{error}</p>}
      {rows.length === 0 ? (
        <p className="empty-copy">{t("forward.empty")}</p>
      ) : (
        <ul className="tool-list">
          {rows.map((row) => (
            <li key={row.id}>
              <span>
                <strong>{row.label}</strong>
                <em>
                  {row.kind} · {row.bindPort}
                  {row.kind !== "dynamic" ? ` → ${row.targetHost}:${row.targetPort}` : ""} · {row.running ? t("forward.running") : t("forward.stopped")}
                </em>
              </span>
              {row.running ? (
                <button type="button" className="ghost" onClick={() => forwardsStop(row.id).then(refresh)}>
                  {t("forward.stop")}
                </button>
              ) : (
                <button type="button" className="ghost" onClick={() => forwardsStart(row.id).then(refresh).catch((cause) => setError(localizeError(locale, explain(cause))))}>
                  {t("forward.start")}
                </button>
              )}
              <button type="button" className="ghost danger" onClick={() => forwardsDelete(row.id).then(refresh)}>
                {t("snippets.delete")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function SnippetPanel({ onSend }: { onSend: (body: string) => string }) {
  const { locale, t } = useI18n();
  const [rows, setRows] = useState<Snippet[]>([]);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [error, setError] = useState("");

  async function refresh() {
    setRows(await snippetsList().catch(() => []));
  }

  useEffect(() => {
    void refresh();
  }, []);

  return (
    <div className="plain-page">
      <h2>{t("snippets.title")}</h2>
      <p className="form-note">{t("snippets.text")}</p>
      <div className="tool-form">
        <input value={title} placeholder={t("snippets.name")} onChange={(event) => setTitle(event.target.value)} />
        <textarea value={body} placeholder={t("snippets.body")} onChange={(event) => setBody(event.target.value)} />
        <button
          type="button"
          className="solid"
          onClick={() => {
            snippetsSave(title, body)
              .then(() => {
                setTitle("");
                setBody("");
                return refresh();
              })
              .catch((cause) => setError(localizeError(locale, explain(cause))));
          }}
        >
          {t("snippets.add")}
        </button>
      </div>
      {error && <p className="form-error">{error}</p>}
      {rows.length === 0 ? (
        <p className="empty-copy">{t("snippets.empty")}</p>
      ) : (
        <ul className="tool-list">
          {rows.map((row) => (
            <li key={row.id}>
              <span>
                <strong>{row.title}</strong>
                <em>{row.body}</em>
              </span>
              <button
                type="button"
                className="ghost"
                onClick={() => {
                  const message = onSend(row.body.endsWith("\n") ? row.body : `${row.body}\n`);
                  setError(message);
                }}
              >
                {t("snippets.send")}
              </button>
              <button type="button" className="ghost danger" onClick={() => snippetsDelete(row.id).then(refresh)}>
                {t("snippets.delete")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function SerialPanel({ onOpen }: { onOpen: (path: string, baud: number) => void }) {
  const { t } = useI18n();
  const [devices, setDevices] = useState<SerialDevice[]>([]);
  const [baud, setBaud] = useState(115200);

  function refresh() {
    serialList().then(setDevices).catch(() => setDevices([]));
  }

  useEffect(() => {
    refresh();
  }, []);

  return (
    <div className="plain-page">
      <h2>{t("serial.title")}</h2>
      <div className="library-tools">
        <label>
          {t("serial.baud")}
          <input type="number" value={baud} onChange={(event) => setBaud(Number(event.target.value))} />
        </label>
        <button type="button" className="ghost" onClick={refresh}>
          {t("serial.refresh")}
        </button>
      </div>
      {devices.length === 0 ? (
        <p className="empty-copy">{t("serial.empty")}</p>
      ) : (
        <ul className="tool-list">
          {devices.map((device) => (
            <li key={device.path}>
              <span>
                <strong>{device.name}</strong>
                <em>{device.path}</em>
              </span>
              <button type="button" className="solid" onClick={() => onOpen(device.path, baud)}>
                {t("serial.open")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
