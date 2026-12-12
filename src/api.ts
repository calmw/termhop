import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DirListing, Host, HostInput } from "./types";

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
