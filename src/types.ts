export type Host = {
  id: string;
  label: string;
  hostname: string;
  port: number;
  username: string;
  groupName: string;
  color: string;
  keyPath: string;
  authMethod: "password" | "key";
  password: string;
  createdAt: number;
  lastConnectedAt: number;
};

export type HostInput = {
  id?: string;
  label: string;
  hostname: string;
  port: number;
  username: string;
  groupName: string;
  color: string;
  keyPath: string;
  authMethod: "password" | "key";
  password: string;
};

export type DirEntry = {
  name: string;
  path: string;
  kind: "folder" | "file";
  size: number;
  modified: string;
};

export type DirListing = {
  path: string;
  parent: string | null;
  entries: DirEntry[];
};

export type SessionKind = "local" | "ssh";

export type TabItem =
  | { id: "vaults"; kind: "vaults"; title: string }
  | { id: "sftp"; kind: "sftp"; title: string }
  | { id: string; kind: "launcher"; title: string }
  | { id: string; kind: "local"; title: string; sessionId: string }
  | { id: string; kind: "ssh"; title: string; sessionId: string; hostId: string };
