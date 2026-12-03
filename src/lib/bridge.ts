// Typed bridge to the Rust backend. Outside Tauri (plain browser preview) it falls back to a mock
// so the UI can be developed and demoed without building the native app.
import type { UnlistenFn } from "@tauri-apps/api/event";
import { mockInvoke, mockListen } from "./mock";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) return mockInvoke(cmd, args) as Promise<T>;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!inTauri) return mockListen(event, cb);
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => cb(e.payload));
}

export async function openUrl(url: string) {
  if (!/^https?:\/\//i.test(url)) return;
  if (!inTauri) {
    window.open(url, "_blank", "noopener");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

export async function windowAction(a: "minimize" | "maximize" | "close") {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (a === "minimize") await w.minimize();
  else if (a === "maximize") await w.toggleMaximize();
  else await w.close();
}

// ---------- types ----------
export interface PnUser {
  sub: string;
  preferred_username?: string;
  name?: string;
  email?: string;
  email_verified?: boolean;
  picture?: string | null;
}

export interface Instance {
  id: string;
  name: string;
  mc_version?: string;
  loader?: "fabric" | "quilt" | "forge" | "neoforge";
  loader_version?: string;
  icon_key?: string;
  last_launch?: number;
  total_played?: number;
  path: string;
}

export interface McVersion {
  version: string;
  type: "release" | "snapshot" | "old_beta" | "old_alpha" | "experiment" | string;
  released?: string;
  recommended?: boolean;
}

export interface LoaderVersion {
  version: string;
  recommended: boolean;
  released?: string;
}

export interface ContentFile {
  file: string;
  raw: string;
  enabled: boolean;
  size: number;
  meta: {
    name?: string | null;
    provider?: "modrinth" | "curseforge" | null;
    project_id?: string | null;
    version_id?: string | null;
    version_number?: string | null;
    hash?: string | null;
    hash_format?: string | null;
    locked?: boolean;
  } | null;
}

export interface PrismInfo {
  found: boolean;
  kind?: string;
  path?: string;
  data_dir: string;
}

export interface McAccount {
  name: string;
  uuid?: string;
  type: string;
  active: boolean;
  skin_url?: string | null;
  skin_variant?: string | null;
  cape_id?: string | null;
  capes?: { id: string; alias?: string; url?: string }[];
  session_valid: boolean;
}

export interface McProfile {
  id: string;
  name: string;
  skins: { id: string; state: "ACTIVE" | "INACTIVE"; url: string; variant: "CLASSIC" | "SLIM"; alias?: string }[];
  capes: { id: string; state: "ACTIVE" | "INACTIVE"; url: string; alias: string }[];
}

export interface PanelStatus {
  connected: boolean;
  url: string;
  account?: { username?: string; email?: string; admin?: boolean } | null;
}

export interface DownloadProgress {
  job: string;
  label: string;
  done: number;
  total?: number | null;
  stage: "starting" | "downloading" | "installing" | "done" | "error" | "prism";
}

export const api = {
  restore: () => call<PnUser | null>("pn_restore"),
  login: () => call<PnUser>("pn_login"),
  logout: () => call<void>("pn_logout"),

  prismInfo: () => call<PrismInfo>("prism_info"),
  mcAccounts: () => call<McAccount[]>("mc_accounts"),
  mcVersions: () => call<McVersion[]>("mc_versions"),
  loaderVersions: (loader: string, mcVersion: string) =>
    call<LoaderVersion[]>("loader_versions", { loader, mcVersion }),
  instances: () => call<Instance[]>("list_instances"),
  createInstance: (spec: { name: string; mc_version: string; loader?: string | null; loader_version?: string | null }) =>
    call<Instance>("create_instance", { spec }),
  renameInstance: (id: string, name: string) => call<void>("rename_instance", { id, name }),
  deleteInstance: (id: string) => call<void>("delete_instance", { id }),
  openInstanceFolder: (id: string) => call<void>("open_instance_folder", { id }),
  instanceContent: (id: string, kind: string) => call<ContentFile[]>("list_instance_content", { id, kind }),
  toggleContent: (id: string, kind: string, file: string, enabled: boolean) =>
    call<string>("toggle_instance_content", { id, kind, file, enabled }),
  removeContent: (id: string, kind: string, file: string) => call<void>("remove_instance_content", { id, kind, file }),
  launch: (id: string, opts: { server?: string | null; profile?: string | null; restart?: boolean } = {}) =>
    call<void>("launch_instance", { id, server: opts.server ?? null, profile: opts.profile ?? null, restart: opts.restart ?? false }),
  running: () => call<string[]>("running_instances"),
  stop: (id: string) => call<void>("stop_instance", { id }),

  mcProfile: (uuid: string) => call<McProfile>("mc_profile", { uuid }),
  skinUpload: (uuid: string, model: string, png: Uint8Array) => call<McProfile>("mc_skin_upload", { uuid, model, png: Array.from(png) }),
  skinUrl: (uuid: string, model: string, url: string) => call<McProfile>("mc_skin_url", { uuid, model, url }),
  skinReset: (uuid: string) => call<McProfile>("mc_skin_reset", { uuid }),
  cape: (uuid: string, capeId: string | null) => call<McProfile>("mc_cape", { uuid, capeId }),

  cf: <T = any>(path: string, query: Record<string, string | number | undefined | null> = {}) =>
    call<T>("cf_request", {
      path,
      query: Object.fromEntries(Object.entries(query).filter(([, v]) => v !== undefined && v !== null && v !== "").map(([k, v]) => [k, String(v)])),
    }),
  openPrism: (instance?: string) => call<void>("open_prism", { instance: instance ?? null }),

  installContent: (instance: string, kind: string, url: string, name: string, meta: unknown = null) =>
    call<string>("install_content", { instance, kind, url, name, meta }),
  installModpack: (url: string, name: string) =>
    call<{ instance: Instance | null; handed_to_prism: boolean }>("install_modpack", { url, name }),

  panelStatus: () => call<PanelStatus>("panel_status"),
  panelConnect: () => call<PanelStatus["account"]>("panel_connect"),
  panelDisconnect: () => call<void>("panel_disconnect"),
  panel: <T = any>(method: string, path: string, body?: unknown) =>
    call<T>("panel_request", { method, path, body: body ?? null }),
  consoleOpen: (server: string) => call<void>("console_open", { server }),
  consoleSend: (server: string, command: string) => call<void>("console_send", { server, command }),
  consoleClose: (server: string) => call<void>("console_close", { server }),
};
