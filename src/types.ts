export type Host = {
  id: string;
  label: string;
  hostname: string;
  port: number;
  username: string;
  groupName: string;
  color: string;
  keyPath: string;
  authMethod: "password" | "key" | "agent";
  password: string;
  forwardAgent: boolean;
  totpSecret: string;
  secretLocked: boolean;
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
  authMethod: "password" | "key" | "agent";
  password: string;
  forwardAgent: boolean;
  totpSecret: string;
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

export type SessionKind = "local" | "ssh" | "serial";

export type TabItem =
  | { id: "vaults"; kind: "vaults"; title: string }
  | { id: "sftp"; kind: "sftp"; title: string }
  | { id: string; kind: "launcher"; title: string }
  | { id: string; kind: "local"; title: string; sessionId: string }
  | { id: string; kind: "ssh"; title: string; sessionId: string; hostId: string }
  | { id: string; kind: "serial"; title: string; sessionId: string; device: string; baud: number };

export type RemoteEntry = {
  name: string;
  path: string;
  kind: "folder" | "file";
  size: number;
  modified: string;
};

export type RemoteListing = {
  path: string;
  entries: RemoteEntry[];
};

export type VaultStatus = {
  configured: boolean;
  unlocked: boolean;
};

export type Snippet = {
  id: string;
  title: string;
  body: string;
};

export type ForwardRule = {
  id: string;
  hostId: string;
  label: string;
  kind: "local" | "remote" | "dynamic";
  bindPort: number;
  targetHost: string;
  targetPort: number;
  running: boolean;
};

export type SerialDevice = {
  path: string;
  name: string;
};
