import { useMemo, useState } from "react";
import { explain, hostsDelete, hostsSave } from "../api";
import { localizeError, useI18n, type MessageKey } from "../i18n";
import type { Host, HostInput } from "../types";
import { ForwardPanel, SnippetPanel, VaultPanel } from "./LibraryTools";

const colors = [
  { id: "orange", value: "#ff5a1f" },
  { id: "magenta", value: "#e23e8c" },
  { id: "teal", value: "#129e9a" },
  { id: "blue", value: "#3b82f6" },
  { id: "amber", value: "#e39b12" },
];

const sections = [
  { id: "hosts", label: "rail.hosts" },
  { id: "keys", label: "rail.keys" },
  { id: "forward", label: "rail.forward" },
  { id: "snippets", label: "rail.snippets" },
  { id: "known", label: "rail.known" },
  { id: "logs", label: "rail.logs" },
] as const satisfies ReadonlyArray<{ id: string; label: MessageKey }>;

type SectionId = (typeof sections)[number]["id"];

type Props = {
  hosts: Host[];
  onChanged: () => void;
  onOpenLocal: () => void;
  onConnect: (host: Host) => void;
  onSplitConnect: (host: Host) => void;
  onSendSnippet: (body: string) => string;
};

const emptyDraft = (groupName: string): HostInput => ({
  label: "",
  hostname: "",
  port: 22,
  username: "",
  groupName,
  color: "orange",
  keyPath: "",
  authMethod: "password",
  password: "",
  forwardAgent: false,
  totpSecret: "",
});

export function HostsView({ hosts, onChanged, onOpenLocal, onConnect, onSplitConnect, onSendSnippet }: Props) {
  const { locale, t } = useI18n();
  const [section, setSection] = useState<SectionId>("hosts");
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<HostInput | null>(null);
  const [showPassword, setShowPassword] = useState(false);
  const [error, setError] = useState("");

  const visible = useMemo(() => hosts.filter((host) => matches(host, query)), [hosts, query]);
  const selected = hosts.find((host) => host.id === selectedId) ?? null;

  async function saveDraft() {
    if (!draft) return;
    setError("");
    try {
      const saved = await hostsSave(draft);
      setSelectedId(saved.id);
      setDraft(null);
      onChanged();
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  function editHost(host: Host) {
    setSelectedId(host.id);
    setShowPassword(false);
    setError("");
    setDraft({
      id: host.id,
      label: host.label,
      hostname: host.hostname,
      port: host.port,
      username: host.username,
      groupName: host.groupName,
      color: host.color,
      keyPath: host.keyPath,
      authMethod: host.authMethod === "agent" ? "agent" : host.authMethod === "key" ? "key" : "password",
      password: host.password,
      forwardAgent: host.forwardAgent,
      totpSecret: host.totpSecret,
    });
  }

  async function removeSelected() {
    if (!selected) return;
    if (!window.confirm(t("host.deleteConfirm", { label: selected.label }))) return;
    await hostsDelete(selected.id);
    setSelectedId(null);
    setDraft(null);
    onChanged();
  }

  return (
    <div className="library">
      <aside className="rail">
        {sections.map((item) => (
          <button
            key={item.id}
            type="button"
            className={section === item.id ? "rail-item active" : "rail-item"}
            onClick={() => setSection(item.id)}
          >
            <RailIcon id={item.id} />
            {t(item.label)}
          </button>
        ))}
      </aside>
      <section className="library-main">
        {section === "hosts" && (
          <>
            <div className="hosts-head">
              <div className="library-search">
                <input
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder={t("host.search")}
                />
                <button type="button" className="ghost" disabled={!selected} onClick={() => selected && onConnect(selected)}>
                  {t("host.connect")}
                </button>
              </div>
              <div className="library-tools">
                <button
                  type="button"
                  className="solid"
                  onClick={() => {
                    setSelectedId(null);
                    setDraft(emptyDraft(t("group.personal")));
                    setShowPassword(false);
                    setError("");
                  }}
                >
                  {t("host.new")}
                </button>
                <button type="button" className="ghost" onClick={onOpenLocal}>
                  {t("host.terminal")}
                </button>
                {selected && (
                  <button type="button" className="ghost danger" onClick={removeSelected}>
                    {t("host.delete")}
                  </button>
                )}
              </div>
            </div>
            <VaultPanel onChanged={onChanged} />
            <div className="host-grid">
              {visible.map((host) => (
                <button
                  key={host.id}
                  type="button"
                  className={host.id === selectedId ? "host-card selected" : "host-card"}
                  onClick={() => editHost(host)}
                  onDoubleClick={() => onConnect(host)}
                >
                  <HostMark color={host.color} />
                  <span>
                    <strong>{host.label}</strong>
                    <em>ssh, {host.username || host.hostname}</em>
                  </span>
                </button>
              ))}
              {visible.length === 0 && <p className="empty-copy">{t("host.empty")}</p>}
            </div>
          </>
        )}
        {section === "keys" && (
          <SimpleList
            title={t("keys.title")}
            hint={t("keys.hint")}
            rows={hosts
              .filter((host) => host.authMethod === "key" && host.keyPath)
              .map((host) => ({ id: host.id, title: host.label, detail: host.keyPath }))}
            empty={t("keys.empty")}
          />
        )}
        {section === "known" && (
          <SimpleList
            title={t("known.title")}
            hint={t("known.hint")}
            rows={hosts.map((host) => ({
              id: host.id,
              title: host.label,
              detail: `${host.username}@${host.hostname}:${host.port}`,
            }))}
            empty={t("known.empty")}
          />
        )}
        {section === "forward" && <ForwardPanel hosts={hosts} />}
        {section === "snippets" && <SnippetPanel onSend={onSendSnippet} />}
        {section === "logs" && <Placeholder title={t("logs.title")} text={t("logs.text")} />}
      </section>
      {section === "hosts" && draft && (
        <aside className="drawer">
          <header>
            <strong>{draft.id ? t("form.edit") : t("form.new")}</strong>
            <button type="button" className="text-btn" onClick={() => setDraft(null)}>
              {t("form.close")}
            </button>
          </header>
          <div className="drawer-block">
          <label>
            {t("form.name")}
            <input value={draft.label} onChange={(event) => setDraft({ ...draft, label: event.target.value })} placeholder={t("form.namePlaceholder")} />
          </label>
          <label>
            {t("form.group")}
            <input value={draft.groupName} onChange={(event) => setDraft({ ...draft, groupName: event.target.value })} />
          </label>
          <label>
            {t("form.address")}
            <input value={draft.hostname} onChange={(event) => setDraft({ ...draft, hostname: event.target.value })} placeholder={t("form.addressPlaceholder")} />
          </label>
          </div>
          <div className="drawer-block">
          <div className="split-fields">
            <label>
              {t("form.port")}
              <input
                type="number"
                min={1}
                max={65535}
                value={draft.port}
                onChange={(event) => setDraft({ ...draft, port: Number(event.target.value) })}
              />
            </label>
            <label>
              {t("form.username")}
              <input value={draft.username} onChange={(event) => setDraft({ ...draft, username: event.target.value })} placeholder="root" />
            </label>
          </div>
          <div className="auth-field">
            <span>{t("form.login")}</span>
            <div className="auth-switch" role="radiogroup" aria-label={t("form.login")}>
              <button
                type="button"
                role="radio"
                aria-checked={draft.authMethod === "password"}
                className={draft.authMethod === "password" ? "active" : ""}
                onClick={() => setDraft({ ...draft, authMethod: "password" })}
              >
                {t("form.passwordLogin")}
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={draft.authMethod === "key"}
                className={draft.authMethod === "key" ? "active" : ""}
                onClick={() => setDraft({ ...draft, authMethod: "key" })}
              >
                {t("form.keyLogin")}
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={draft.authMethod === "agent"}
                className={draft.authMethod === "agent" ? "active" : ""}
                onClick={() => setDraft({ ...draft, authMethod: "agent" })}
              >
                {t("form.agentLogin")}
              </button>
            </div>
          </div>
          {draft.authMethod === "password" ? (
            <label>
              <span className="label-row">
                {t("form.password")}
                <button type="button" className="text-btn" onClick={() => setShowPassword((shown) => !shown)}>
                  {showPassword ? t("form.hide") : t("form.show")}
                </button>
              </span>
              <input
                type={showPassword ? "text" : "password"}
                value={draft.password}
                autoComplete="off"
                onChange={(event) => setDraft({ ...draft, password: event.target.value })}
                placeholder={t("form.passwordPlaceholder")}
              />
            </label>
          ) : (
            <label>
              {t("form.keyPath")}
              <input
                value={draft.keyPath}
                onChange={(event) => setDraft({ ...draft, keyPath: event.target.value })}
                placeholder="~/.ssh/id_ed25519"
              />
            </label>
          )}
          {draft.authMethod !== "password" && (
            <label className="check-row">
              <input
                type="checkbox"
                checked={draft.forwardAgent}
                onChange={(event) => setDraft({ ...draft, forwardAgent: event.target.checked })}
              />
              {t("form.forwardAgent")}
            </label>
          )}
          <label>
            {t("form.totp")}
            <input
              value={draft.totpSecret}
              onChange={(event) => setDraft({ ...draft, totpSecret: event.target.value })}
              placeholder={t("form.totpPlaceholder")}
              autoComplete="off"
            />
          </label>
          </div>
          <div className="color-row">
            {colors.map((color) => (
              <button
                key={color.id}
                type="button"
                className={draft.color === color.id ? "color-dot selected" : "color-dot"}
                style={{ background: color.value }}
                onClick={() => setDraft({ ...draft, color: color.id })}
                aria-label={color.id}
              />
            ))}
          </div>
          {error && <p className="form-error">{error}</p>}
          <p className="form-note">
            {draft.authMethod === "password" ? t("form.passwordNote") : draft.authMethod === "agent" ? t("form.agentNote") : t("form.keyNote")}
          </p>
          <div className="drawer-actions">
          {selected && (
            <>
              <button type="button" className="solid wide" onClick={() => onConnect(selected)}>
                {t("host.connect")}
              </button>
              <button type="button" className="ghost wide" onClick={() => onSplitConnect(selected)}>
                {t("split.host")}
              </button>
            </>
          )}
          <button type="button" className={selected ? "ghost wide" : "solid wide"} onClick={saveDraft}>
            {t("form.save")}
          </button>
          </div>
        </aside>
      )}
    </div>
  );
}

function matches(host: Host, query: string) {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  const haystack = `${host.label} ${host.hostname} ${host.username} ${host.groupName}`.toLowerCase();
  if (haystack.includes(needle)) return true;
  const at = needle.match(/^([^@]+)@(.+)$/);
  if (!at) return false;
  return host.username.toLowerCase().includes(at[1]) && host.hostname.toLowerCase().includes(at[2]);
}

export function HostMark({ color }: { color: string }) {
  const value = colors.find((item) => item.id === color)?.value ?? colors[0].value;
  return (
    <span className="host-mark" style={{ background: value }}>
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M3 4.5h10M3 8h6M3 11.5h8" />
      </svg>
    </span>
  );
}

function SimpleList({
  title,
  hint,
  rows,
  empty,
}: {
  title: string;
  hint: string;
  rows: Array<{ id: string; title: string; detail: string }>;
  empty: string;
}) {
  return (
    <div className="plain-page">
      <h2>{title}</h2>
      <p className="form-note">{hint}</p>
      {rows.length === 0 ? (
        <p className="empty-copy">{empty}</p>
      ) : (
        <ul className="plain-list">
          {rows.map((row) => (
            <li key={row.id}>
              <strong>{row.title}</strong>
              <em>{row.detail}</em>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Placeholder({ title, text }: { title: string; text: string }) {
  return (
    <div className="plain-page">
      <h2>{title}</h2>
      <p className="empty-copy">{text}</p>
    </div>
  );
}

function RailIcon({ id }: { id: SectionId }) {
  const path = {
    hosts: "M3 4h10M3 8h10M3 12h6",
    keys: "M8 3a3 3 0 0 1 0 6L7 10H5v2H3v-2l3.2-1.2A3 3 0 0 1 8 3z",
    forward: "M3 8h10M9 4l4 4-4 4",
    snippets: "M5 3h6v10H5zM7 6h2M7 8.5h2",
    known: "M8 2.5l4.5 2v4.2c0 2.6-1.8 4.4-4.5 5.3C5.3 13.1 3.5 11.3 3.5 8.7V4.5L8 2.5z",
    logs: "M4 3h8v10H4zM6 6h4M6 8.5h4M6 11h2",
  }[id];
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d={path} />
    </svg>
  );
}
