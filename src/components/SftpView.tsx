import { useEffect, useRef, useState } from "react";
import { explain, listDir, sftpDownload, sftpList, sftpMkdir, sftpRead, sftpRemove, sftpUpload, sftpWrite } from "../api";
import { localizeError, useI18n } from "../i18n";
import type { DirListing, Host, RemoteEntry, RemoteListing } from "../types";

const MAX_EDIT_BYTES = 1024 * 1024;

type EditorState = {
  hostId: string;
  path: string;
  name: string;
  base: string;
  draft: string;
  newline: "\n" | "\r\n";
  loading: boolean;
  saving: boolean;
  saved: boolean;
};

type Props = {
  hosts: Host[];
  onConnect: (host: Host) => void;
};

export function SftpView({ hosts, onConnect }: Props) {
  const { locale, t } = useI18n();
  const [listing, setListing] = useState<DirListing | null>(null);
  const [remote, setRemote] = useState<RemoteListing | null>(null);
  const [hostId, setHostId] = useState<string>("");
  const [localPick, setLocalPick] = useState<string>("");
  const [remotePick, setRemotePick] = useState<string>("");
  const [editor, setEditor] = useState<EditorState | null>(null);
  const [error, setError] = useState("");
  const editRequest = useRef(0);

  async function openLocal(path?: string) {
    setError("");
    try {
      setListing(await listDir(path));
      setLocalPick("");
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  async function openRemote(id: string, path: string) {
    setError("");
    setHostId(id);
    try {
      setRemote(await sftpList(id, path));
      setRemotePick("");
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  useEffect(() => {
    void openLocal();
  }, []);

  const crumbs = listing ? listing.path.split("/").filter(Boolean) : [];
  const host = hosts.find((item) => item.id === hostId) ?? null;
  const remoteCrumbs = remote && remote.path !== "." ? remote.path.split("/").filter(Boolean) : [];
  const pickedFile = remote?.entries.find((item) => item.path === remotePick && item.kind === "file") ?? null;

  function confirmClose() {
    if (!editor || editor.loading || editor.draft === editor.base) return true;
    return window.confirm(t("sftp.unsaved"));
  }

  async function openEditor(entry: RemoteEntry) {
    if (!confirmClose()) return;
    if (entry.size > MAX_EDIT_BYTES) {
      setError(t("error.fileTooBig"));
      return;
    }
    setError("");
    const request = editRequest.current + 1;
    editRequest.current = request;
    const editorHost = hostId;
    setEditor({ hostId: editorHost, path: entry.path, name: entry.name, base: "", draft: "", newline: "\n", loading: true, saving: false, saved: false });
    try {
      const file = await sftpRead(editorHost, entry.path);
      if (editRequest.current !== request) return;
      const draft = file.content.replace(/\r\n/g, "\n");
      setEditor({
        hostId: editorHost,
        path: entry.path,
        name: entry.name,
        base: draft,
        draft,
        newline: file.content.includes("\r\n") ? "\r\n" : "\n",
        loading: false,
        saving: false,
        saved: false,
      });
    } catch (cause) {
      if (editRequest.current !== request) return;
      setEditor(null);
      setError(localizeError(locale, explain(cause)));
    }
  }

  async function saveEditor() {
    if (!editor || editor.loading || editor.saving) return;
    const saving = editor;
    const content = saving.newline === "\r\n" ? saving.draft.replace(/\n/g, "\r\n") : saving.draft;
    setEditor({ ...saving, saving: true, saved: false });
    try {
      await sftpWrite(saving.hostId, saving.path, content);
      setEditor((current) =>
        current && current.hostId === saving.hostId && current.path === saving.path
          ? { ...current, base: saving.draft, saving: false, saved: true }
          : current,
      );
      if (remote && saving.hostId === hostId) setRemote(await sftpList(hostId, remote.path));
    } catch (cause) {
      setEditor((current) =>
        current && current.hostId === saving.hostId && current.path === saving.path ? { ...current, saving: false, saved: false } : current,
      );
      setError(localizeError(locale, explain(cause)));
    }
  }

  async function act(action: () => Promise<void>) {
    setError("");
    try {
      await action();
      if (hostId && remote) await openRemote(hostId, remote.path);
      if (listing) await openLocal(listing.path);
    } catch (cause) {
      setError(localizeError(locale, explain(cause)));
    }
  }

  return (
    <div className="sftp">
      <section className="sftp-local">
        <header>
          <strong>{t("sftp.local")}</strong>
          <div className="crumbs">
            <button type="button" disabled={!listing?.parent} onClick={() => listing?.parent && openLocal(listing.parent)}>
              {t("sftp.up")}
            </button>
            <span>/</span>
            {crumbs.map((crumb, index) => {
              const path = `/${crumbs.slice(0, index + 1).join("/")}`;
              return (
                <button key={path} type="button" onClick={() => openLocal(path)}>
                  {crumb}
                </button>
              );
            })}
          </div>
        </header>
        <FileRows
          rows={(listing?.entries ?? []).map((entry) => ({
            id: entry.path,
            name: entry.name,
            kind: entry.kind,
            size: entry.size,
            modified: entry.modified,
          }))}
          picked={localPick}
          onPick={setLocalPick}
          onOpen={(row) => row.kind === "folder" && openLocal(row.id)}
          labels={{ name: t("sftp.name"), modified: t("sftp.modified"), size: t("sftp.size"), kind: t("sftp.kind"), folder: t("sftp.folder"), file: t("sftp.file") }}
        />
      </section>
      <section className="sftp-remote">
        <header>
          <strong>{t("sftp.remote")}</strong>
          <select
            value={hostId}
            onChange={(event) => {
              const next = event.target.value;
              if (next) void openRemote(next, ".");
              else {
                setHostId("");
                setRemote(null);
              }
            }}
          >
            <option value="">{t("sftp.pickHost")}</option>
            {hosts.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </header>
        <p className="form-note">{t("sftp.connectCopy")}</p>
        {remote && (
          <div className="crumbs">
            <button type="button" onClick={() => openRemote(hostId, parentPath(remote.path))}>
              {t("sftp.up")}
            </button>
            {remoteCrumbs.map((crumb, index) => {
              const path = remoteCrumbs.slice(0, index + 1).join("/");
              return (
                <button key={path} type="button" onClick={() => openRemote(hostId, path)}>
                  {crumb}
                </button>
              );
            })}
          </div>
        )}
        <div className="library-tools">
          <button type="button" className="ghost" disabled={!localPick || !remote} onClick={() => remote && act(() => sftpUpload(hostId, localPick, remote.path))}>
            {t("sftp.upload")}
          </button>
          <button
            type="button"
            className="ghost"
            disabled={!remotePick || !listing}
            onClick={() => listing && act(() => sftpDownload(hostId, remotePick, listing.path))}
          >
            {t("sftp.download")}
          </button>
          <button
            type="button"
            className="ghost"
            disabled={!remote}
            onClick={() => {
              const name = window.prompt(t("sftp.mkdir"));
              if (name && remote) void act(() => sftpMkdir(hostId, joinRemote(remote.path, name)));
            }}
          >
            {t("sftp.mkdir")}
          </button>
          <button
            type="button"
            className="ghost"
            disabled={!pickedFile}
            onClick={() => pickedFile && void openEditor(pickedFile)}
          >
            {t("sftp.edit")}
          </button>
          <button
            type="button"
            className="ghost danger"
            disabled={!remotePick}
            onClick={() => {
              const entry = remote?.entries.find((item) => item.path === remotePick);
              if (entry) void act(() => sftpRemove(hostId, entry.path, entry.kind));
            }}
          >
            {t("sftp.delete")}
          </button>
          {host && (
            <button type="button" className="ghost" onClick={() => onConnect(host)}>
              {t("sftp.connect")}
            </button>
          )}
        </div>
        {error && <p className="form-error">{error}</p>}
        <FileRows
          rows={(remote?.entries ?? []).map((entry) => ({
            id: entry.path,
            name: entry.name,
            kind: entry.kind,
            size: entry.size,
            modified: entry.modified,
          }))}
          picked={remotePick}
          onPick={setRemotePick}
          onOpen={(row) => {
            if (row.kind === "folder") {
              void openRemote(hostId, row.id);
              return;
            }
            const entry = remote?.entries.find((item) => item.path === row.id);
            if (entry?.kind === "file") void openEditor(entry);
          }}
          labels={{ name: t("sftp.name"), modified: t("sftp.modified"), size: t("sftp.size"), kind: t("sftp.kind"), folder: t("sftp.folder"), file: t("sftp.file") }}
        />
      </section>
      {editor && (
        <section className="remote-editor">
          <header>
            <div>
              <strong>{editor.name}</strong>
              <span>{editor.path}</span>
            </div>
            <button type="button" className="solid" disabled={editor.loading || editor.saving || editor.draft === editor.base} onClick={() => void saveEditor()}>
              {editor.saving ? t("sftp.saving") : t("sftp.save")}
            </button>
            <button
              type="button"
              className="ghost"
              onClick={() => {
                if (!confirmClose()) return;
                editRequest.current += 1;
                setEditor(null);
              }}
            >
              {t("sftp.close")}
            </button>
          </header>
          {editor.saved && editor.draft === editor.base && <p className="form-note">{t("sftp.saved")}</p>}
          <textarea
            value={editor.draft}
            disabled={editor.loading || editor.saving}
            spellCheck={false}
            aria-label={editor.name}
            onChange={(event) => setEditor({ ...editor, draft: event.target.value, saved: false })}
          />
        </section>
      )}
    </div>
  );
}

function parentPath(path: string) {
  if (!path || path === ".") return ".";
  const parts = path.split("/").filter(Boolean);
  parts.pop();
  return parts.join("/") || ".";
}

function joinRemote(dir: string, name: string) {
  if (!dir || dir === ".") return name;
  return `${dir.replace(/\/$/, "")}/${name}`;
}

function FileRows({
  rows,
  picked,
  onPick,
  onOpen,
  labels,
}: {
  rows: Array<{ id: string; name: string; kind: string; size: number; modified: string }>;
  picked: string;
  onPick: (id: string) => void;
  onOpen: (row: { id: string; kind: string }) => void;
  labels: { name: string; modified: string; size: string; kind: string; folder: string; file: string };
}) {
  return (
    <div className="file-table">
      <div className="file-row head">
        <span>{labels.name}</span>
        <span>{labels.modified}</span>
        <span>{labels.size}</span>
        <span>{labels.kind}</span>
      </div>
      {rows.map((row) => (
        <button
          key={row.id}
          type="button"
          className={row.id === picked ? "file-row picked" : "file-row"}
          onClick={() => onPick(row.id)}
          onDoubleClick={() => onOpen(row)}
        >
          <span>{row.kind === "folder" ? `📁 ${row.name}` : row.name}</span>
          <span>{row.modified}</span>
          <span>{row.kind === "folder" ? "—" : formatSize(row.size)}</span>
          <span>{row.kind === "folder" ? labels.folder : labels.file}</span>
        </button>
      ))}
    </div>
  );
}

function formatSize(size: number) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}
