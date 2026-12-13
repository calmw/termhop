import { useEffect, useRef, useState, type MouseEvent } from "react";
import { explain, listDir, onSftpConflict, onSftpProgress, sftpCancelTransfer, sftpChmod, sftpDisconnect, sftpDownload, sftpList, sftpMkdir, sftpRemove, sftpRename, sftpResolveConflict, sftpUpload, type TransferConflict, type TransferProgress } from "../api";
import { localizeError, useI18n } from "../i18n";
import { useNotice } from "../toast";
import type { DirListing, Host, RemoteEntry, RemoteListing } from "../types";
import { HostMark } from "./HostsView";

type PermState = {
  path: string;
  name: string;
  mode: string;
  saving: boolean;
};

type Props = {
  hosts: Host[];
  onConnect: (host: Host) => void;
};

type Nav = { trail: string[]; at: number };
type FileMenu = { side: "local" | "remote"; id: string; name: string; kind: string; x: number; y: number };

const emptyNav: Nav = { trail: [], at: 0 };

function pushNav(nav: Nav, path: string): Nav {
  const base = nav.trail.slice(0, nav.at + 1);
  if (base[base.length - 1] === path) return { trail: base, at: Math.max(0, base.length - 1) };
  const trail = [...base, path];
  return { trail, at: trail.length - 1 };
}

export function SftpView({ hosts, onConnect }: Props) {
  const { locale, t } = useI18n();
  const setError = useNotice();
  const [listing, setListing] = useState<DirListing | null>(null);
  const [remote, setRemote] = useState<RemoteListing | null>(null);
  const [hostId, setHostId] = useState<string>("");
  const [localPick, setLocalPick] = useState<string>("");
  const [remotePick, setRemotePick] = useState<string>("");
  const [localNav, setLocalNav] = useState<Nav>(emptyNav);
  const [remoteNav, setRemoteNav] = useState<Nav>(emptyNav);
  const [localQuery, setLocalQuery] = useState("");
  const [remoteQuery, setRemoteQuery] = useState("");
  const [showLocalDots, setShowLocalDots] = useState(false);
  const [showRemoteDots, setShowRemoteDots] = useState(false);
  const [menu, setMenu] = useState<FileMenu | null>(null);
  const [perm, setPerm] = useState<PermState | null>(null);
  const [pendingDelete, setPendingDelete] = useState<{ id: string; name: string; kind: string } | null>(null);
  const [nameAsk, setNameAsk] = useState<{ mode: "rename" | "mkdir"; path: string; value: string } | null>(null);
  const [nameDraft, setNameDraft] = useState("");
  const [localBusy, setLocalBusy] = useState(true);
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [busyLabel, setBusyLabel] = useState<"sftp.loading" | "sftp.deleting" | "sftp.working" | "sftp.saving">("sftp.loading");
  const [remoteSlow, setRemoteSlow] = useState(false);
  const [transfer, setTransfer] = useState<TransferProgress | null>(null);
  const [transferring, setTransferring] = useState(false);
  const [conflict, setConflict] = useState<TransferConflict | null>(null);
  const [picking, setPicking] = useState(false);
  const [hostQuery, setHostQuery] = useState("");
  const menuRef = useRef<HTMLDivElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const localRequest = useRef(0);
  const remoteRequest = useRef(0);
  const remoteSession = useRef(0);
  const remoteBusyRef = useRef(false);

  function markRemoteBusy(value: boolean) {
    remoteBusyRef.current = value;
    setRemoteBusy(value);
  }

  async function loadLocal(path?: string) {
    const request = localRequest.current + 1;
    localRequest.current = request;
    setLocalBusy(true);
    setError("");
    try {
      const next = await listDir(path);
      if (localRequest.current !== request) return null;
      setListing(next);
      setLocalPick("");
      return next;
    } catch (cause) {
      if (localRequest.current !== request) return null;
      setError(localizeError(locale, explain(cause)));
      return null;
    } finally {
      if (localRequest.current === request) setLocalBusy(false);
    }
  }

  async function goLocal(path?: string) {
    setLocalQuery("");
    const next = await loadLocal(path);
    if (next) setLocalNav((nav) => pushNav(nav, next.path));
    return next != null;
  }

  async function stepLocal(delta: number) {
    const path = localNav.trail[localNav.at + delta];
    if (path == null) return;
    setLocalQuery("");
    const next = await loadLocal(path);
    if (next) setLocalNav((nav) => ({ ...nav, at: nav.at + delta }));
  }

  async function loadRemote(id: string, path: string) {
    const request = remoteRequest.current + 1;
    const session = remoteSession.current;
    remoteRequest.current = request;
    setBusyLabel("sftp.loading");
    markRemoteBusy(true);
    setError("");
    try {
      const next = await sftpList(id, path, session);
      if (remoteRequest.current !== request || remoteSession.current !== session) return null;
      setHostId(id);
      setRemote(next);
      setRemotePick("");
      return next;
    } catch (cause) {
      if (remoteRequest.current !== request || remoteSession.current !== session || explain(cause) === "主机已关闭") return null;
      setError(localizeError(locale, explain(cause)));
      return null;
    } finally {
      if (remoteRequest.current === request) markRemoteBusy(false);
    }
  }

  async function goRemote(id: string, path: string) {
    if (remoteBusyRef.current) return false;
    setRemoteQuery("");
    const next = await loadRemote(id, normalizeRemote(path));
    if (next) setRemoteNav((nav) => pushNav(nav, next.path || path));
    return next != null;
  }

  function closeHost() {
    const id = hostId;
    const ticket = remoteSession.current;
    remoteSession.current += 1;
    remoteRequest.current += 1;
    if (id) void sftpDisconnect(id, ticket);
    setHostId("");
    setRemote(null);
    setRemoteNav(emptyNav);
    setRemoteQuery("");
    setRemotePick("");
    markRemoteBusy(false);
    setPerm(null);
    setPendingDelete(null);
    setNameAsk(null);
    setMenu(null);
    setPicking(false);
    setHostQuery("");
    setError("");
  }

  async function chooseHost(id: string) {
    setRemoteQuery("");
    setPicking(false);
    setHostQuery("");
    const ticket = remoteSession.current;
    setHostId(id);
    const next = await loadRemote(id, ".");
    if (remoteSession.current !== ticket) return;
    if (next) {
      setRemoteNav({ trail: [next.path || "."], at: 0 });
      return;
    }
    setHostId("");
    setRemote(null);
    setRemoteNav(emptyNav);
  }

  async function stepRemote(delta: number) {
    if (remoteBusyRef.current) return;
    const path = remoteNav.trail[remoteNav.at + delta];
    if (path == null || !hostId) return;
    setRemoteQuery("");
    const next = await loadRemote(hostId, path);
    if (next) setRemoteNav((nav) => ({ ...nav, at: nav.at + delta }));
  }

  useEffect(() => {
    void goLocal();
  }, []);

  useEffect(() => {
    if (!remoteBusy) {
      setRemoteSlow(false);
      return;
    }
    const timer = window.setTimeout(() => setRemoteSlow(true), 250);
    return () => window.clearTimeout(timer);
  }, [remoteBusy]);

  useEffect(() => {
    if (!nameAsk) return;
    const input = nameInput.current;
    if (!input) return;
    input.focus();
    if (nameAsk.mode === "rename") input.select();
  }, [nameAsk]);

  useEffect(() => {
    if (!menu) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMenu(null);
    };
    const onPointer = (event: PointerEvent) => {
      if (event.target instanceof Node && menuRef.current?.contains(event.target)) return;
      setMenu(null);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
    };
  }, [menu]);

  const host = hosts.find((item) => item.id === hostId) ?? null;

  function openPerm(entry: RemoteEntry) {
    if (!remote) return;
    setError("");
    setPerm({
      name: entry.name,
      path: childPath(remote.path, entry.name),
      mode: /^[0-7]{3,4}$/.test(entry.mode) ? entry.mode : "644",
      saving: false,
    });
  }

  function setPermMode(mode: string) {
    setPerm((current) => (current ? { ...current, mode: mode.replace(/[^0-7]/g, "").slice(0, 4) } : current));
  }

  function togglePermBit(index: number) {
    setPerm((current) => {
      if (!current) return current;
      const bits = octalBits(current.mode);
      bits[index] = !bits[index];
      return { ...current, mode: bitsToOctal(bits, current.mode) };
    });
  }

  async function savePerm() {
    if (!perm || perm.saving || !remote || remoteBusyRef.current) return;
    if (!/^[0-7]{3,4}$/.test(perm.mode)) {
      setError(t("sftp.modeInvalid"));
      return;
    }
    const saving = perm;
    const ticket = remoteSession.current;
    setPerm({ ...saving, saving: true });
    setError("");
    setBusyLabel("sftp.saving");
    markRemoteBusy(true);
    try {
      await sftpChmod(hostId, saving.path, saving.mode, ticket);
      if (remoteSession.current !== ticket) return;
      await loadRemote(hostId, remote.path);
      setPerm(null);
    } catch (cause) {
      if (remoteSession.current !== ticket || explain(cause) === "主机已关闭") {
        if (remoteSession.current === ticket) markRemoteBusy(false);
        return;
      }
      markRemoteBusy(false);
      setPerm((current) => (current ? { ...current, saving: false } : current));
      setError(localizeError(locale, explain(cause)));
    }
  }

  async function act(action: () => Promise<void>, label: "sftp.loading" | "sftp.deleting" | "sftp.working" = "sftp.working") {
    if (remoteBusyRef.current) return;
    const ticket = remoteSession.current;
    setError("");
    setBusyLabel(label);
    markRemoteBusy(true);
    try {
      await action();
      if (remoteSession.current !== ticket) return;
      if (hostId && remote) await loadRemote(hostId, remote.path);
      else markRemoteBusy(false);
    } catch (cause) {
      if (remoteSession.current !== ticket || explain(cause) === "主机已关闭") {
        if (remoteSession.current === ticket) markRemoteBusy(false);
        return;
      }
      const message = localizeError(locale, explain(cause));
      if (hostId && remote && remoteSession.current === ticket) await loadRemote(hostId, remote.path);
      if (remoteSession.current === ticket) setError(message);
      else markRemoteBusy(false);
    }
  }

  async function runTransfer(direction: "upload" | "download", name: string, action: () => Promise<void>) {
    if (transferring) return;
    const remotePath = remote?.path;
    const localPath = listing?.path;
    const ticket = remoteSession.current;
    const activeHost = hostId;
    setError("");
    setTransferring(true);
    setTransfer({ direction, name, percent: 0, transferred: "", rate: "", eta: "", stalled: false, files: 1, phase: "connecting" });
    let unlisten = () => {};
    let unlistenConflict = () => {};
    try {
      unlisten = await onSftpProgress((progress) => setTransfer(progress));
      unlistenConflict = await onSftpConflict((next) => setConflict(next));
      await action();
      if (remoteSession.current !== ticket) return;
      if (direction === "upload") setRemoteQuery("");
      if (direction === "download") setLocalQuery("");
      if (activeHost && remotePath) await loadRemote(activeHost, remotePath);
      if (localPath) await loadLocal(localPath);
    } catch (cause) {
      const message = explain(cause);
      if (message === "传输已取消") {
        if (remoteSession.current === ticket) {
          if (activeHost && remotePath) await loadRemote(activeHost, remotePath);
          if (localPath) await loadLocal(localPath);
        }
      } else if (remoteSession.current === ticket && message !== "主机已关闭") {
        setError(localizeError(locale, message));
      }
    } finally {
      unlisten();
      unlistenConflict();
      setConflict(null);
      setTransfer(null);
      setTransferring(false);
    }
  }

  function placeMenu(event: MouseEvent) {
    return {
      x: Math.max(8, Math.min(event.clientX, window.innerWidth - 200)),
      y: Math.max(8, Math.min(event.clientY, window.innerHeight - 280)),
    };
  }

  function openFileMenu(side: "local" | "remote", row: FileRow, event: MouseEvent) {
    event.preventDefault();
    window.getSelection()?.removeAllRanges();
    if (side === "local") setLocalPick(row.id);
    else setRemotePick(row.id);
    setMenu({ side, id: row.id, name: row.name, kind: row.kind, ...placeMenu(event) });
  }

  function openPaneMenu(side: "local" | "remote", event: MouseEvent) {
    event.preventDefault();
    window.getSelection()?.removeAllRanges();
    setMenu({ side, id: "", name: "", kind: "", ...placeMenu(event) });
  }

  function askName(mode: "rename" | "mkdir", path: string, value: string) {
    setNameDraft(value);
    setNameAsk({ mode, path, value });
  }

  function submitName() {
    if (!nameAsk || !remote) return;
    const name = nameDraft.trim();
    if (!name || name === "." || name === ".." || name.includes("/") || name.includes("\\")) {
      setError(t("sftp.nameInvalid"));
      return;
    }
    const ask = nameAsk;
    setNameAsk(null);
    if (ask.mode === "rename") {
      if (name === ask.value) return;
      void act(() => sftpRename(hostId, ask.path, joinRemote(parentPath(ask.path), name), remoteSession.current));
      return;
    }
    void act(() => sftpMkdir(hostId, joinRemote(remote.path, name), remoteSession.current));
  }

  const localRows = (listing?.entries ?? [])
    .filter((entry) => visibleName(entry.name, localQuery, showLocalDots))
    .map((entry) => ({ id: entry.path, name: entry.name, kind: entry.kind as string, size: entry.size, modified: entry.modified }));
  const remoteRows = (remote?.entries ?? [])
    .filter((entry) => visibleName(entry.name, remoteQuery, showRemoteDots))
    .map((entry) => ({ id: entry.path, name: entry.name, kind: entry.kind as string, size: entry.size, modified: entry.modified }));
  const fileLabels = { name: t("sftp.name"), modified: t("sftp.modified"), size: t("sftp.size"), kind: t("sftp.kind"), folder: t("sftp.folder"), file: t("sftp.file"), link: t("sftp.link") };

  useEffect(() => {
    if (localPick && !(listing?.entries.some((entry) => entry.path === localPick && visibleName(entry.name, localQuery, showLocalDots)))) {
      setLocalPick("");
    }
  }, [localPick, listing, localQuery, showLocalDots]);

  useEffect(() => {
    if (remotePick && !(remote?.entries.some((entry) => entry.path === remotePick && visibleName(entry.name, remoteQuery, showRemoteDots)))) {
      setRemotePick("");
    }
  }, [remotePick, remote, remoteQuery, showRemoteDots]);

  const localHiddenNote = onlyHidden(listing?.entries, localQuery, showLocalDots)
    ? { label: t("sftp.onlyHidden"), action: t("sftp.showHidden"), onShow: () => setShowLocalDots(true) }
    : null;
  const remoteHiddenNote = onlyHidden(remote?.entries, remoteQuery, showRemoteDots)
    ? { label: t("sftp.onlyHidden"), action: t("sftp.showHidden"), onShow: () => setShowRemoteDots(true) }
    : null;

  function paneMenu(side: "local" | "remote", event: MouseEvent) {
    const target = event.target as HTMLElement;
    if (target.closest(".file-row:not(.head), button, input, select, textarea")) return;
    openPaneMenu(side, event);
  }

  return (
    <div className="sftp" onContextMenu={(event) => event.preventDefault()}>
      <section className="sftp-local" onContextMenu={(event) => paneMenu("local", event)}>
        <header className="sftp-pane-head">
          <div className="sftp-pane-title">
            <strong>{t("sftp.local")}</strong>
            <input className="sftp-filter" value={localQuery} placeholder={t("sftp.filter")} aria-label={t("sftp.filter")} onChange={(event) => setLocalQuery(event.target.value)} />
          </div>
          <div className="crumbs">
            <button type="button" className="crumb-step" aria-label={t("sftp.back")} disabled={localNav.at <= 0} onClick={() => void stepLocal(-1)}>
              ‹
            </button>
            <button type="button" className="crumb-step" aria-label={t("sftp.forward")} disabled={localNav.at >= localNav.trail.length - 1} onClick={() => void stepLocal(1)}>
              ›
            </button>
            <button type="button" disabled={!listing?.parent} onClick={() => listing?.parent && void goLocal(listing.parent)}>
              {t("sftp.up")}
            </button>
            <PathField value={listing?.path ?? ""} label={t("sftp.path")} onSubmit={(path) => goLocal(path)} />
          </div>
        </header>
        <FileRows
          rows={localRows}
          picked={localPick}
          onPick={setLocalPick}
          onOpen={(row) => row.kind === "folder" && void goLocal(row.id)}
          onMenu={(row, event) => openFileMenu("local", row, event)}
          onBackgroundMenu={(event) => openPaneMenu("local", event)}
          hiddenNote={localHiddenNote}
          emptyLabel={localQuery.trim() ? t("sftp.noMatch") : t("sftp.empty")}
          busy={localBusy}
          loadingLabel={t("sftp.loading")}
          labels={fileLabels}
        />
      </section>
      <section className="sftp-remote" onContextMenu={(event) => hostId && paneMenu("remote", event)}>
        {hostId ? (
        <>
        <header className="sftp-pane-head">
          <div className="sftp-pane-title">
            {host && <HostMark color={host.color} compact />}
            <strong>{host?.label ?? t("sftp.remote")}</strong>
            <input className="sftp-filter" value={remoteQuery} placeholder={t("sftp.filter")} aria-label={t("sftp.filter")} onChange={(event) => setRemoteQuery(event.target.value)} />
          </div>
        </header>
        {remote && (
          <div className="crumbs">
            <button type="button" className="crumb-step" aria-label={t("sftp.back")} disabled={remoteNav.at <= 0} onClick={() => void stepRemote(-1)}>
              ‹
            </button>
            <button type="button" className="crumb-step" aria-label={t("sftp.forward")} disabled={remoteNav.at >= remoteNav.trail.length - 1} onClick={() => void stepRemote(1)}>
              ›
            </button>
            <button type="button" disabled={remote.path === "." || remote.path === "/"} onClick={() => void goRemote(hostId, parentPath(remote.path))}>
              {t("sftp.up")}
            </button>
            <PathField value={remotePathLabel(remote.path)} label={t("sftp.path")} onSubmit={(path) => remoteBusyRef.current ? Promise.resolve(false) : goRemote(hostId, path)} />
          </div>
        )}
        <div className="library-tools">
          <button
            type="button"
            className="ghost"
            disabled={!remotePick || !listing || transferring}
            onClick={() => {
              if (!listing || !remotePick) return;
              const entry = remote?.entries.find((item) => item.path === remotePick);
              void runTransfer("download", entry?.name ?? remotePick, () => sftpDownload(hostId, remotePick, listing.path, entry?.kind ?? "file", remoteSession.current));
            }}
          >
            {t("sftp.download")}
          </button>
          <button
            type="button"
            className="ghost"
            disabled={!remote}
            onClick={() => {
              if (remote) askName("mkdir", remote.path, "");
            }}
          >
            {t("sftp.mkdir")}
          </button>
          {host && (
            <button type="button" className="ghost" onClick={() => onConnect(host)}>
              {t("sftp.connect")}
            </button>
          )}
          <button type="button" className="ghost" onClick={closeHost}>
            {t("sftp.closeHost")}
          </button>
        </div>
        <FileRows
          rows={remoteRows}
          picked={remotePick}
          onPick={setRemotePick}
          onOpen={(row) => {
            if (row.kind === "folder") void goRemote(hostId, childPath(remote?.path ?? ".", row.name));
          }}
          onMenu={(row, event) => openFileMenu("remote", row, event)}
          onBackgroundMenu={(event) => openPaneMenu("remote", event)}
          hiddenNote={remoteHiddenNote}
          emptyLabel={remoteQuery.trim() ? t("sftp.noMatch") : t("sftp.empty")}
          busy={remote ? remoteSlow : remoteBusy}
          loadingLabel={t(busyLabel)}
          labels={fileLabels}
        />
        </>
        ) : picking ? (
          <HostPicker
            hosts={hosts}
            query={hostQuery}
            onQuery={setHostQuery}
            title={t("sftp.pickHost")}
            search={t("new.search")}
            empty={hosts.length === 0 ? t("sftp.noHosts") : t("sftp.noMatch")}
            cancel={t("sftp.pickCancel")}
            onCancel={() => { setPicking(false); setHostQuery(""); }}
            onChoose={(id) => void chooseHost(id)}
          />
        ) : (
          <div className="sftp-connect">
            <div className="sftp-connect-mark" aria-hidden="true">
              <svg viewBox="0 0 24 24">
                <rect x="3" y="4" width="18" height="12" rx="2" />
                <path d="M8 20h8M12 16v4" />
              </svg>
            </div>
            <h2>{t("sftp.connectTitle")}</h2>
            <p>{hosts.length === 0 ? t("sftp.noHosts") : t("sftp.connectCopy")}</p>
            <button type="button" className="solid" disabled={hosts.length === 0} onClick={() => { setHostQuery(""); setPicking(true); }}>
              {t("sftp.pickHost")}
            </button>
          </div>
        )}
      </section>
      {nameAsk && (
        <div className="confirm-mask" role="presentation" onClick={() => setNameAsk(null)}>
          <section className="confirm-card" role="dialog" aria-modal="true" aria-labelledby="sftp-name-title" onClick={(event) => event.stopPropagation()}>
            <p id="sftp-name-title">{nameAsk.mode === "rename" ? t("sftp.rename") : t("sftp.mkdir")}</p>
            <input
              ref={nameInput}
              className="confirm-input"
              value={nameDraft}
              aria-label={nameAsk.mode === "rename" ? t("sftp.renamePrompt") : t("sftp.mkdir")}
              placeholder={nameAsk.mode === "rename" ? t("sftp.renamePrompt") : t("sftp.mkdir")}
              spellCheck={false}
              autoFocus
              onChange={(event) => setNameDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submitName();
                } else if (event.key === "Escape") {
                  event.preventDefault();
                  setNameAsk(null);
                }
              }}
            />
            <div className="confirm-actions">
              <button type="button" className="ghost" onClick={() => setNameAsk(null)}>
                {t("sftp.deleteCancel")}
              </button>
              <button type="button" className="solid" onClick={() => submitName()}>
                {t("sftp.nameConfirm")}
              </button>
            </div>
          </section>
        </div>
      )}
      {conflict && (
        <div className="confirm-mask" role="presentation">
          <section className="confirm-card" role="dialog" aria-modal="true" aria-labelledby="sftp-conflict-title">
            <p id="sftp-conflict-title">{t("sftp.conflict", { name: conflict.name })}</p>
            <div className="confirm-actions wrap">
              <button type="button" className="ghost" onClick={() => { setConflict(null); void sftpResolveConflict("cancel"); }}>
                {t("sftp.deleteCancel")}
              </button>
              <button type="button" className="ghost" onClick={() => { setConflict(null); void sftpResolveConflict("skip"); }}>
                {t("sftp.skip")}
              </button>
              {conflict.folder && (
                <button type="button" className="ghost" onClick={() => { setConflict(null); void sftpResolveConflict("skipAll"); }}>
                  {t("sftp.skipAll")}
                </button>
              )}
              {conflict.folder && (
                <button type="button" className="ghost" onClick={() => { setConflict(null); void sftpResolveConflict("overwriteAll"); }}>
                  {t("sftp.overwriteAll")}
                </button>
              )}
              <button type="button" className="solid" onClick={() => { setConflict(null); void sftpResolveConflict("overwrite"); }}>
                {t("sftp.overwrite")}
              </button>
            </div>
          </section>
        </div>
      )}
      {pendingDelete && (
        <div className="confirm-mask" role="presentation" onClick={() => setPendingDelete(null)}>
          <section className="confirm-card" role="dialog" aria-modal="true" aria-labelledby="sftp-delete-title" onClick={(event) => event.stopPropagation()}>
            <p id="sftp-delete-title">{t(pendingDelete.kind === "folder" ? "sftp.deleteFolder" : "sftp.deleteFile", { name: pendingDelete.name })}</p>
            <div className="confirm-actions">
              <button type="button" className="ghost" onClick={() => setPendingDelete(null)}>
                {t("sftp.deleteCancel")}
              </button>
              <button
                type="button"
                className="solid danger"
                onClick={() => {
                  const next = pendingDelete;
                  setPendingDelete(null);
                  void act(() => sftpRemove(hostId, next.id, next.kind, remoteSession.current), "sftp.deleting");
                }}
              >
                {t("sftp.delete")}
              </button>
            </div>
          </section>
        </div>
      )}
      {perm && (
        <section className="perm-panel">
          <header>
            <div>
              <strong>{perm.name}</strong>
              <span>{perm.path}</span>
            </div>
            <button type="button" className="ghost" onClick={() => setPerm(null)}>
              {t("sftp.close")}
            </button>
          </header>
          <label className="perm-octal">
            {t("sftp.modeOctal")}
            <input value={perm.mode} inputMode="numeric" aria-label={t("sftp.modeOctal")} spellCheck={false} onChange={(event) => setPermMode(event.target.value)} />
          </label>
          <div className="perm-grid">
            <span />
            <span>{t("sftp.read")}</span>
            <span>{t("sftp.write")}</span>
            <span>{t("sftp.exec")}</span>
            {[t("sftp.owner"), t("sftp.group"), t("sftp.other")].map((label, group) => (
              <div key={label} className="perm-row">
                <span>{label}</span>
                {octalBits(perm.mode).slice(group * 3, group * 3 + 3).map((checked, bit) => (
                  <label key={bit}>
                    <input type="checkbox" checked={checked} onChange={() => togglePermBit(group * 3 + bit)} />
                  </label>
                ))}
              </div>
            ))}
          </div>
          <button type="button" className="solid" disabled={perm.saving || !/^[0-7]{3,4}$/.test(perm.mode)} onClick={() => void savePerm()}>
            {perm.saving ? t("sftp.saving") : t("sftp.save")}
          </button>
        </section>
      )}
      {menu && (
        <div ref={menuRef} className="file-menu" style={{ left: menu.x, top: menu.y }} role="menu">
          {menu.id && menu.side === "local" && menu.kind === "folder" && (
            <button type="button" className="primary" onClick={() => { setMenu(null); void goLocal(menu.id); }}>
              {t("sftp.open")}
            </button>
          )}
          {menu.id && menu.side === "remote" && menu.kind === "folder" && (
            <button
              type="button"
              className="primary"
              onClick={() => {
                const entry = remote?.entries.find((item) => item.path === menu.id);
                setMenu(null);
                if (entry) void goRemote(hostId, childPath(remote?.path ?? ".", entry.name));
              }}
            >
              {t("sftp.open")}
            </button>
          )}
          {menu.id && menu.side === "remote" && (
            <button
              type="button"
              className={menu.kind === "file" ? "primary" : undefined}
              onClick={() => {
                const entry = remote?.entries.find((item) => item.path === menu.id);
                setMenu(null);
                if (entry) openPerm(entry);
              }}
            >
              {t("sftp.edit")}
            </button>
          )}
          {menu.id && menu.side === "local" && remote && (menu.kind === "file" || menu.kind === "folder") && (
            <button type="button" disabled={transferring} onClick={() => { const id = menu.id; const name = menu.name; setMenu(null); void runTransfer("upload", name, () => sftpUpload(hostId, id, remote.path, remoteSession.current)); }}>
              {t("sftp.toRemote")}
            </button>
          )}
          {menu.id && menu.side === "remote" && (
            <button type="button" onClick={() => { const id = menu.id; const name = menu.name; setMenu(null); askName("rename", id, name); }}>
              {t("sftp.rename")}
            </button>
          )}
          {menu.id && menu.side === "remote" && (
            <button type="button" className="danger" onClick={() => { const id = menu.id; const kind = menu.kind; const name = menu.name; setMenu(null); setPendingDelete({ id, name, kind }); }}>
              {t("sftp.delete")}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              const side = menu.side;
              setMenu(null);
              if (side === "local") void loadLocal(listing?.path);
              else if (hostId && remote && !remoteBusyRef.current) void loadRemote(hostId, remote.path);
            }}
          >
            {t("sftp.refresh")}
          </button>
          <button
            type="button"
            onClick={() => {
              const side = menu.side;
              setMenu(null);
              if (side === "local") setShowLocalDots((value) => !value);
              else setShowRemoteDots((value) => !value);
            }}
          >
            {(menu.side === "local" ? showLocalDots : showRemoteDots) ? t("sftp.hideHidden") : t("sftp.showHidden")}
          </button>
          {menu.side === "remote" && hostId && (
            <button type="button" className="separated" onClick={() => { setMenu(null); closeHost(); }}>
              {t("sftp.closeHost")}
            </button>
          )}
        </div>
      )}
      {transfer && (
        <div className="transfer-bar" role="status">
          <div className="transfer-meta">
            <strong>{transfer.direction === "upload" ? t("sftp.uploading") : t("sftp.downloading")}</strong>
            <span className="name">{transfer.name}</span>
            <span className="stats">{transferStats(transfer, t)}</span>
            <button type="button" className="ghost transfer-cancel" onClick={() => void sftpCancelTransfer()}>
              {t("sftp.cancelTransfer")}
            </button>
          </div>
          <div className={transfer.phase === "connecting" ? "transfer-track connecting" : "transfer-track"}>
            <i style={transfer.phase === "connecting" ? undefined : { width: `${Math.min(100, Math.max(0, transfer.percent))}%` }} />
          </div>
        </div>
      )}
    </div>
  );
}

function HostPicker({
  hosts,
  query,
  onQuery,
  title,
  search,
  empty,
  cancel,
  onCancel,
  onChoose,
}: {
  hosts: Host[];
  query: string;
  onQuery: (value: string) => void;
  title: string;
  search: string;
  empty: string;
  cancel: string;
  onCancel: () => void;
  onChoose: (id: string) => void;
}) {
  const needle = query.trim().toLowerCase();
  const rows = hosts.filter((item) => !needle || `${item.label} ${item.hostname} ${item.username}`.toLowerCase().includes(needle));
  return (
    <div className="sftp-picker">
      <header>
        <strong>{title}</strong>
        <button type="button" className="ghost" onClick={onCancel}>
          {cancel}
        </button>
      </header>
      <input className="sftp-filter" value={query} placeholder={search} aria-label={search} onChange={(event) => onQuery(event.target.value)} />
      <ul>
        {rows.map((item) => (
          <li key={item.id}>
            <button type="button" onClick={() => onChoose(item.id)}>
              <HostMark color={item.color} compact />
              <span>
                <strong>{item.label}</strong>
                <em>
                  {item.username}@{item.hostname}
                </em>
              </span>
            </button>
          </li>
        ))}
        {rows.length === 0 && <li className="empty-copy">{empty}</li>}
      </ul>
    </div>
  );
}

function transferStats(transfer: TransferProgress, t: (key: "sftp.transferConnecting" | "sftp.transferStalled" | "sftp.transferEta" | "sftp.transferFile", vars?: Record<string, string | number>) => string) {
  if (transfer.phase === "connecting") return t("sftp.transferConnecting");
  const parts: string[] = [];
  if (transfer.files > 1) parts.push(t("sftp.transferFile", { n: transfer.files }));
  if (transfer.percent > 0 || transfer.transferred) parts.push(`${transfer.percent}%`);
  if (transfer.transferred) parts.push(transfer.transferred);
  parts.push(transfer.stalled ? t("sftp.transferStalled") : transfer.rate);
  if (!transfer.stalled && transfer.eta) parts.push(t("sftp.transferEta", { eta: transfer.eta }));
  return parts.filter(Boolean).join(" · ");
}

function octalBits(mode: string) {
  const digits = mode.padStart(3, "0").slice(-3);
  const bits: boolean[] = [];
  for (const digit of digits) {
    const value = Number.parseInt(digit, 8);
    const flags = Number.isNaN(value) ? 0 : value;
    bits.push(Boolean(flags & 4), Boolean(flags & 2), Boolean(flags & 1));
  }
  return bits;
}

function bitsToOctal(bits: boolean[], previous: string) {
  let body = "";
  for (let group = 0; group < 3; group += 1) {
    let value = 0;
    if (bits[group * 3]) value += 4;
    if (bits[group * 3 + 1]) value += 2;
    if (bits[group * 3 + 2]) value += 1;
    body += String(value);
  }
  return previous.length === 4 ? `${previous[0]}${body}` : body;
}

function remotePathLabel(path: string) {
  if (!path || path === ".") return "~";
  return path;
}

function normalizeRemote(path: string) {
  const next = path.trim();
  if (!next || next === "~") return ".";
  if (next.startsWith("~/")) return next.slice(2) || ".";
  return next;
}

function parentPath(path: string) {
  if (!path || path === "." || path === "/") return path === "/" ? "/" : ".";
  const absolute = path.startsWith("/");
  const parts = path.split("/").filter(Boolean);
  parts.pop();
  if (!parts.length) return absolute ? "/" : ".";
  return absolute ? `/${parts.join("/")}` : parts.join("/");
}

function onlyHidden(entries: Array<{ name: string }> | undefined, query: string, showDots: boolean) {
  if (showDots || !entries?.length) return false;
  const needle = query.trim().toLowerCase();
  const matched = entries.filter((entry) => !needle || entry.name.toLowerCase().includes(needle));
  return matched.length > 0 && matched.every((entry) => entry.name.startsWith("."));
}

function visibleName(name: string, query: string, showDots: boolean) {
  if (!showDots && name.startsWith(".")) return false;
  const needle = query.trim().toLowerCase();
  return !needle || name.toLowerCase().includes(needle);
}

function joinRemote(dir: string, name: string) {
  const base = name.trim().replace(/^\/+|\/+$/g, "").split("/").filter(Boolean).pop() ?? "";
  if (!base || base === "." || base === "..") return dir || ".";
  if (!dir || dir === ".") return base;
  return `${dir.replace(/\/+$/, "")}/${base}`;
}

function childPath(dir: string, name: string) {
  return joinRemote(dir, name);
}

function PathField({ value, label, onSubmit }: { value: string; label: string; onSubmit: (path: string) => Promise<boolean> }) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  const inputRef = useRef<HTMLInputElement>(null);
  const closing = useRef(false);

  useEffect(() => {
    if (!editing) setDraft(value);
  }, [value, editing]);

  useEffect(() => {
    if (!editing) return;
    const input = inputRef.current;
    if (!input) return;
    input.focus();
    const end = input.value.length;
    input.setSelectionRange(end, end);
  }, [editing]);

  function close(submit: boolean) {
    if (closing.current) return;
    closing.current = true;
    setEditing(false);
    const next = draft.trim();
    if (!submit || !next || next === value) {
      setDraft(value);
      return;
    }
    void onSubmit(next).then((ok) => {
      if (!ok) setDraft(value);
    });
  }

  if (!editing) {
    return (
      <button type="button" className="sftp-path" aria-label={label} onClick={() => { closing.current = false; setDraft(value); setEditing(true); }}>
        {value}
      </button>
    );
  }

  return (
    <input
      ref={inputRef}
      className="sftp-path editing"
      value={draft}
      aria-label={label}
      spellCheck={false}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => close(true)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          close(true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          close(false);
        }
      }}
    />
  );
}

type FileRow = { id: string; name: string; kind: string; size: number; modified: string };

function FileRows({
  rows,
  picked,
  onPick,
  onOpen,
  onMenu,
  onBackgroundMenu,
  hiddenNote,
  emptyLabel,
  busy,
  loadingLabel,
  labels,
}: {
  rows: FileRow[];
  picked: string;
  onPick: (id: string) => void;
  onOpen: (row: FileRow) => void;
  onMenu: (row: FileRow, event: MouseEvent) => void;
  onBackgroundMenu: (event: MouseEvent) => void;
  hiddenNote: { label: string; action: string; onShow: () => void } | null;
  emptyLabel: string;
  busy: boolean;
  loadingLabel: string;
  labels: { name: string; modified: string; size: string; kind: string; folder: string; file: string; link: string };
}) {
  return (
    <div className="file-pane">
    <div
      className={busy ? "file-table busy" : "file-table"}
      aria-busy={busy}
      onContextMenu={(event) => {
        const target = event.target as HTMLElement;
        if (target.closest(".file-row:not(.head)")) return;
        onBackgroundMenu(event);
      }}
    >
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
          onContextMenu={(event) => onMenu(row, event)}
        >
          <span>{row.kind === "folder" ? `📁 ${row.name}` : row.name}</span>
          <span>{row.modified}</span>
          <span>{row.kind === "folder" ? "—" : formatSize(row.size)}</span>
          <span>{row.kind === "folder" ? labels.folder : row.kind === "link" ? labels.link : labels.file}</span>
        </button>
      ))}
      {rows.length === 0 && !busy && hiddenNote && (
        <div className="file-empty">
          <p>{hiddenNote.label}</p>
          <button type="button" className="ghost" onClick={hiddenNote.onShow}>
            {hiddenNote.action}
          </button>
        </div>
      )}
      {rows.length === 0 && !busy && !hiddenNote && (
        <div className="file-empty">
          <p>{emptyLabel}</p>
        </div>
      )}
    </div>
    {busy && (
      <div className="file-loading" role="status">
        <i />
        <span>{loadingLabel}</span>
      </div>
    )}
    </div>
  );
}

function formatSize(size: number) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}
