export interface Source {
  id: number;
  name: string;
  prefix: string;
  url: string;
  fetch_mode: "auto" | "manual";
  interval_minutes: number;
  enabled: number;
  user_agent: string;
  exclude_regex: string;
  node_count: number;
  sub_userinfo: string;
  last_success_at: string | null;
  last_attempt_at: string | null;
  last_error: string;
  sort_order: number;
  pulling: boolean;
  next_pull_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface SourceInput {
  name: string;
  prefix: string;
  url: string;
  fetch_mode: "auto" | "manual";
  interval_minutes: number;
  enabled: boolean;
  user_agent: string;
  exclude_regex: string;
}

export interface Template {
  id: number;
  name: string;
  kind: "mihomo" | "loon";
  url: string;
  interval_minutes: number;
  cached_content: string;
  last_success_at: string | null;
  last_attempt_at: string | null;
  last_error: string;
}

export interface FetchLog {
  id: number;
  target_type: string;
  target_name: string;
  status: "success" | "error";
  level: "debug" | "info" | "warn" | "error";
  node_count: number;
  message: string;
  detail: string;
  duration_ms: number;
  created_at: string;
}

export interface Settings {
  sub_token: string;
  profile_name: string;
  global_exclude_regex: string;
  dedup_enabled: boolean;
  filter_invalid_enabled: boolean;
  log_retention_days: number;
  auth_enabled: boolean;
  next_scheduler_tick_at: string | null;
}

export interface PullResult {
  ok: boolean;
  node_count: number;
  message: string;
}

export interface VersionInfo {
  version: string;
  commit: string;
}

export interface NodeSummary {
  name: string;
  type: string;
  server: string;
  port: number;
}

const TOKEN_KEY = "dusk_sub_session";

export function getSessionToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function setSessionToken(token: string | null) {
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    ...(init?.headers as Record<string, string>),
  };
  const token = getSessionToken();
  if (token) headers["Authorization"] = `Bearer ${token}`;

  const res = await fetch(path, { ...init, headers });
  if (res.status === 401) {
    setSessionToken(null);
    throw new Error("UNAUTHORIZED");
  }
  if (!res.ok) {
    const text = await res.text();
    throw new Error(text || `HTTP ${res.status}`);
  }
  if (res.status === 204) return undefined as T;
  return res.json();
}

export const api = {
  getVersion: () => req<VersionInfo>("/api/version"),
  authStatus: () => req<{ auth_enabled: boolean }>("/api/auth/status"),
  login: (password: string) =>
    req<{ token: string | null; auth_enabled: boolean }>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ password }),
    }),
  listSources: () => req<Source[]>("/api/sources"),
  createSource: (data: SourceInput) =>
    req<Source>("/api/sources", { method: "POST", body: JSON.stringify(data) }),
  updateSource: (id: number, data: Partial<SourceInput>) =>
    req<Source>(`/api/sources/${id}`, { method: "PUT", body: JSON.stringify(data) }),
  reorderSources: (ids: number[]) =>
    req<void>("/api/sources/reorder", { method: "PUT", body: JSON.stringify({ ids }) }),
  deleteSource: (id: number) => req<void>(`/api/sources/${id}`, { method: "DELETE" }),
  pullSource: (id: number, body?: { override_url?: string; raw_content?: string }) =>
    req<PullResult>(`/api/sources/${id}/pull`, {
      method: "POST",
      body: body ? JSON.stringify(body) : "{}",
    }),
  cancelPull: (id: number) =>
    req<PullResult>(`/api/sources/${id}/cancel`, { method: "POST" }),
  previewNodes: (id: number) =>
    req<{ nodes: NodeSummary[]; total: number }>(`/api/sources/${id}/nodes`),
  listTemplates: () => req<Template[]>("/api/templates"),
  updateTemplate: (
    id: number,
    data: { url?: string; interval_minutes?: number; cached_content?: string }
  ) => req<Template>(`/api/templates/${id}`, { method: "PUT", body: JSON.stringify(data) }),
  pullTemplate: (id: number) =>
    req<PullResult>(`/api/templates/${id}/pull`, { method: "POST" }),
  getSettings: () => req<Settings>("/api/settings"),
  updateSettings: (data: {
    profile_name?: string;
    global_exclude_regex?: string;
    dedup_enabled?: boolean;
    filter_invalid_enabled?: boolean;
    log_retention_days?: number;
  }) => req<Settings>("/api/settings", { method: "PUT", body: JSON.stringify(data) }),
  rotateToken: () => req<Settings>("/api/settings/rotate-token", { method: "POST" }),
  resetSettings: () => req<Settings>("/api/settings/reset", { method: "POST" }),
  listLogs: (level?: string) =>
    req<FetchLog[]>(level && level !== "all" ? `/api/logs?level=${level}` : "/api/logs"),
  exportLogsBlob: async (): Promise<Blob> => {
    const headers: Record<string, string> = {};
    const token = getSessionToken();
    if (token) headers["Authorization"] = `Bearer ${token}`;
    const res = await fetch("/api/logs/export", { headers });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return res.blob();
  },
};
