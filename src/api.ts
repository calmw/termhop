import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DirListing, ForwardRule, Host, HostInput, RemoteListing, Snippet, VaultStatus } from "./types";

export function hostsList() {
  return invoke<Host[]>("hosts_list");
}

export function hostsSave(input: HostInput) {
  return invoke<Host>("hosts_save", { input });
}

export function hostsDelete(id: string) {
  return invoke<void>("hosts_delete", { id });
}

export function listDir(path?: string) {
  return invoke<DirListing>("list_dir", { path });
}

export function termOpenLocal(id: string, cols: number, rows: number) {
  return invoke<void>("term_open_local", { id, cols, rows });
}

export function termOpenSsh(id: string, hostId: string, cols: number, rows: number) {
  return invoke<void>("term_open_ssh", { id, hostId, cols, rows });
}

export function sftpList(hostId: string, path: string, ticket: number) {
  return invoke<RemoteListing>("sftp_list", { hostId, path, ticket });
}

export function sftpMkdir(hostId: string, path: string, ticket: number) {
  return invoke<void>("sftp_mkdir", { hostId, path, ticket });
}

export function sftpRemove(hostId: string, path: string, kind: string, ticket: number) {
  return invoke<void>("sftp_remove", { hostId, path, kind, ticket });
}

export function sftpRename(hostId: string, from: string, to: string, ticket: number) {
  return invoke<void>("sftp_rename", { hostId, from, to, ticket });
}

export function sftpDisconnect(hostId: string, ticket: number) {
  return invoke<void>("sftp_disconnect", { hostId, ticket });
}

export type TransferProgress = {
  direction: "upload" | "download";
  name: string;
  percent: number;
  transferred: string;
  rate: string;
  eta: string;
  stalled: boolean;
  files: number;
  phase: "connecting" | "transfer";
};

export function sftpUpload(hostId: string, localPath: string, remoteDir: string, ticket: number) {
  return invoke<void>("sftp_upload", { hostId, localPath, remoteDir, ticket });
}

export function sftpDownload(hostId: string, remotePath: string, localDir: string, kind: string, ticket: number) {
  return invoke<void>("sftp_download", { hostId, remotePath, localDir, kind, ticket });
}

export type TransferConflict = {
  name: string;
  path: string;
  folder: boolean;
};

export function sftpResolveConflict(choice: "overwrite" | "skip" | "overwriteAll" | "skipAll" | "cancel") {
  return invoke<void>("sftp_resolve_conflict", { choice });
}

export function onSftpConflict(handler: (conflict: TransferConflict) => void): Promise<UnlistenFn> {
  return listen<TransferConflict>("sftp-conflict", (event) => handler(event.payload));
}

export function sftpCancelTransfer() {
  return invoke<void>("sftp_cancel_transfer");
}

export function onSftpProgress(handler: (progress: TransferProgress) => void): Promise<UnlistenFn> {
  return listen<TransferProgress>("sftp-progress", (event) => handler(event.payload));
}

export function sftpChmod(hostId: string, path: string, mode: string, ticket: number) {
  return invoke<void>("sftp_chmod", { hostId, path, mode, ticket });
}

export function vaultStatus() {
  return invoke<VaultStatus>("vault_status");
}

export function vaultSetup(password: string, confirm: string) {
  return invoke<void>("vault_setup", { password, confirm });
}

export function vaultUnlock(password: string) {
  return invoke<void>("vault_unlock", { password });
}

export function vaultLock() {
  return invoke<void>("vault_lock");
}

export function vaultTouchEnable() {
  return invoke<void>("vault_touch_enable");
}

export function vaultTouchUnlock() {
  return invoke<void>("vault_touch_unlock");
}

export function snippetsList() {
  return invoke<Snippet[]>("snippets_list");
}

export function snippetsSave(title: string, body: string) {
  return invoke<Snippet>("snippets_save", { title, body });
}

export function snippetsDelete(id: string) {
  return invoke<void>("snippets_delete", { id });
}

export function forwardsList() {
  return invoke<ForwardRule[]>("forwards_list");
}

export function forwardsSave(input: Omit<ForwardRule, "id" | "running"> & { id?: string }) {
  return invoke<ForwardRule>("forwards_save", { input });
}

export function forwardsDelete(id: string) {
  return invoke<void>("forwards_delete", { id });
}

export function forwardsStart(id: string) {
  return invoke<void>("forwards_start", { id });
}

export function forwardsStop(id: string) {
  return invoke<void>("forwards_stop", { id });
}

export function termWrite(id: string, data: string) {
  return invoke<void>("term_write", { id, data });
}

export function termResize(id: string, cols: number, rows: number) {
  return invoke<void>("term_resize", { id, cols, rows });
}

export function termClose(id: string) {
  return invoke<void>("term_close", { id });
}

export function onTermData(id: string, handler: (data: string) => void): Promise<UnlistenFn> {
  return listen<string>(`term-data-${id}`, (event) => handler(event.payload));
}

export function onTermExit(id: string, handler: () => void): Promise<UnlistenFn> {
  return listen(`term-exit-${id}`, () => handler());
}

export function explain(error: unknown) {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

export function decodeBase64(payload: string) {
  const binary = atob(payload);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}
