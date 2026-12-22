// Typed bridge to the Rust backend. Outside Tauri (plain browser preview) it falls back to a mock
// so the UI can be developed and demoed without building the native app.
import type { UnlistenFn } from "@tauri-apps/api/event";
import { mockInvoke, mockListen } from "./mock";
import { convertFileSrc } from "@tauri-apps/api/core";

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

/** URL for a local file inside the launcher's data folder (instance pictures, screenshots…). */
export function fileUrl(path: string | null | undefined): string | null {
  if (!path || !inTauri) return null;
  return convertFileSrc(path);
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
  icon_path?: string | null;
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

export interface LogEntry { name: string; kind: "log" | "crash"; size: number; modified: number }
export interface World { folder: string; modified: number; size: number; icon: string | null }
export interface Screenshot { name: string; path: string; modified: number }
export interface InstanceSettings {
  override_memory: boolean; min_mem: number; max_mem: number;
  override_java_args: boolean; jvm_args: string;
  override_window: boolean; width: number; height: number; maximized: boolean;
}
export interface GlobalSettings { min_mem: number; max_mem: number; jvm_args: string; width: number; height: number; maximized: boolean; system_mem: number }

export interface CompatIssue {
  severity: "error" | "warning";
  kind: "missing" | "version" | "breaks" | "conflicts" | "duplicate" | "loader" | "minecraft" | "unknown";
  file: string;
  mod_name: string;
  message: string;
  needs?: string | null;
  other_file?: string | null;
  mod_id?: string | null;
  other_mod_id?: string | null;
  range?: string | null;
}
export interface CompatReport { checked: number; mods: { file: string; id: string; name: string; version: string; loader: string }[]; issues: CompatIssue[] }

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

export type ServerKind = "vanilla" | "paper" | "purpur" | "folia" | "fabric" | "quilt" | "forge" | "neoforge" | "velocity" | "bungeecord";
export interface LocalServer {
  id: string;
  name: string;
  kind: ServerKind;
  mc_version: string;
  loader_version?: string | null;
  memory_mb: number;
  port: number;
  java_major: number;
  created: number;
  launch: string;
  path: string;
  state: "installing" | "failed" | "stopped" | "starting" | "running" | "stopping";
}
export interface NewLocalServer {
  name: string; kind: ServerKind; mc_version: string; loader_version?: string | null;
  memory_mb: number; port: number; eula: boolean;
  motd?: string; gamemode?: string; difficulty?: string; max_players?: number; online_mode?: boolean;
}
export interface AppUpdate {
  current: string;
  auto: boolean;
  state: "idle" | "checking" | "up_to_date" | "available" | "downloading" | "ready" | "installing" | "error";
  version: string | null;
  notes: string | null;
  progress: number | null;
  error: string | null;
  last_check: number | null;
  updated_from: string | null;
  dev: boolean;
}
export interface ServerPlayer { name: string; uuid: string }
export interface ServerBan { name: string; uuid: string; reason: string; source: string; created: string; expires: string }
export interface ServerPlayers {
  running: boolean;
  online: string[];
  whitelist_on: boolean;
  online_mode: boolean;
  max_players: number;
  whitelist: ServerPlayer[];
  ops: (ServerPlayer & { level: number })[];
  banned: ServerBan[];
  banned_ips: ServerBan[];
  known: ServerPlayer[];
}
export type PlayerAction = "whitelist_add" | "whitelist_remove" | "whitelist_on" | "whitelist_off" | "op" | "deop" | "ban" | "pardon" | "ban_ip" | "pardon_ip" | "kick";
export interface ServerBackup { file: string; size: number; created: number }
export interface LocalServerStats { state: string; memory: number; cpu: number; uptime: number }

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
  checkMods: (id: string) => call<CompatReport>("check_mods", { id }),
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
    call<{ instance: Instance | null; handed_to_prism: boolean; blocked: { project_id: number; file_id: number; page_url?: string }[] }>("install_modpack", { url, name }),

  gameLog: (id: string, offset: number) => call<{ text: string; offset: number; reset: boolean }>("game_log", { id, offset }),
  listLogs: (id: string) => call<LogEntry[]>("list_logs", { id }),
  readLog: (id: string, kind: string, name: string) => call<string>("read_log", { id, kind, name }),
  installMap: (instance: string, url: string, name: string, resourcePackUrl?: string | null) =>
    call<string>("install_map", { instance, url, name, resourcePackUrl: resourcePackUrl ?? null }),
  installSchematic: (instance: string, url: string, name: string, format: string) => call<string>("install_schematic", { instance, url, name, format }),
  listSchematics: (id: string) => call<{ file: string; folder: string; format: string; size: number; mod: string }[]>("list_schematics", { id }),
  removeSchematic: (id: string, folder: string, file: string) => call<void>("remove_schematic", { id, folder, file }),
  installDatapack: (instance: string, world: string, url: string, name: string) => call<string>("install_datapack", { instance, world, url, name }),
  listDatapacks: (id: string, world: string) => call<{ file: string; size: number; folder: boolean }[]>("list_datapacks", { id, world }),
  removeDatapack: (id: string, world: string, file: string) => call<void>("remove_datapack", { id, world, file }),
  uploadLog: (id: string, kind: string, name: string, expires: string) =>
    call<{ url: string; raw_url?: string; expires_at?: string; truncated: boolean }>("upload_log", { id, kind, name, expires }),
  openGameFolder: (id: string, sub = "") => call<void>("open_game_folder", { id, sub }),
  worlds: (id: string) => call<World[]>("list_worlds", { id }),
  screenshots: (id: string) => call<Screenshot[]>("list_screenshots", { id }),
  deleteScreenshot: (id: string, name: string) => call<void>("delete_screenshot", { id, name }),
  setInstanceIcon: (id: string, image: Uint8Array) => call<string>("set_instance_icon", { id, image: Array.from(image) }),
  clearInstanceIcon: (id: string) => call<void>("clear_instance_icon", { id }),
  globalSettings: () => call<GlobalSettings>("get_global_settings"),
  saveGlobalSettings: (s: GlobalSettings) => call<void>("save_global_settings", { s }),
  instanceSettings: (id: string) => call<InstanceSettings>("get_instance_settings", { id }),
  saveInstanceSettings: (id: string, s: InstanceSettings) => call<void>("save_instance_settings", { id, s }),
  changeVersion: (id: string, mcVersion: string, loader: string | null, loaderVersion: string | null) =>
    call<void>("change_instance_version", { id, mcVersion, loader, loaderVersion }),

  msaStart: () => call<{ user_code: string; verification_uri: string; expires_in: number }>("msa_start"),
  msaCancel: () => call<void>("msa_cancel"),
  msaRemove: (uuid: string) => call<void>("msa_remove", { uuid }),
  msaSetDefault: (uuid: string) => call<void>("msa_set_default", { uuid }),
  msaRefresh: (uuid: string) => call<void>("msa_refresh", { uuid }),

  serverVersions: (kind: string) => call<string[]>("server_versions", { kind }),
  localServers: () => call<LocalServer[]>("list_local_servers"),
  createLocalServer: (spec: NewLocalServer) => call<LocalServer>("create_local_server", { spec }),
  updateLocalServer: (id: string, name: string, memoryMb: number, port: number | null = null) => call<LocalServer>("update_local_server", { id, name, memoryMb, port }),
  reinstallLocalServer: (id: string) => call<void>("reinstall_local_server", { id }),
  deleteLocalServer: (id: string) => call<void>("delete_local_server", { id }),
  openLocalServerFolder: (id: string, sub = "") => call<void>("open_local_server_folder", { id, sub }),
  serverProperties: (id: string) => call<string | null>("get_server_properties", { id }),
  saveServerProperties: (id: string, text: string) => call<void>("save_server_properties", { id, text }),
  serverIcon: (id: string) => call<string | null>("get_server_icon", { id }),
  setServerIcon: (id: string, png: string | null) => call<void>("set_server_icon", { id, png }),
  serverPlayers: (id: string) => call<ServerPlayers>("server_players", { id }),
  serverPlayerAction: (id: string, action: PlayerAction, target = "", reason: string | null = null) =>
    call<{ message: string | null }>("server_player_action", { id, action, target, reason }),
  serverBackups: (id: string) => call<ServerBackup[]>("list_server_backups", { id }),
  createServerBackup: (id: string) => call<ServerBackup>("create_server_backup", { id }),
  restoreServerBackup: (id: string, file: string) => call<void>("restore_server_backup", { id, file }),
  deleteServerBackup: (id: string, file: string) => call<void>("delete_server_backup", { id, file }),
  proxyConfig: (id: string) => call<string | null>("get_proxy_config", { id }),
  saveProxyConfig: (id: string, text: string) => call<void>("save_proxy_config", { id, text }),
  copyModsToServer: (id: string, instance: string) => call<{ copied: string[]; skipped: string[] }>("copy_mods_to_server", { id, instance }),
  startLocalServer: (id: string) => call<void>("start_local_server", { id }),
  stopLocalServer: (id: string, force = false) => call<void>("stop_local_server", { id, force }),
  localServerCommand: (id: string, command: string) => call<void>("local_server_command", { id, command }),
  localServerLog: (id: string) => call<string[]>("local_server_log", { id }),
  localServerStats: () => call<Record<string, LocalServerStats>>("local_server_stats"),
  installServerPlugin: (id: string, url: string, filename: string) => call<string>("install_server_plugin", { id, url, filename }),
  serverPlugins: (id: string) => call<{ file: string; size: number; enabled: boolean }[]>("list_server_plugins", { id }),
  removeServerPlugin: (id: string, file: string) => call<void>("remove_server_plugin", { id, file }),
  toggleServerPlugin: (id: string, file: string, enabled: boolean) => call<string>("toggle_server_plugin", { id, file, enabled }),
  panelInstallFile: (server: string, directory: string, url: string, filename: string) => call<string>("panel_install_file", { server, directory, url, filename }),
  panelWriteFile: (server: string, file: string, text: string) => call<void>("panel_write_file", { server, file, text }),
  panelReadFileBase64: (server: string, file: string) => call<string | null>("panel_read_file_base64", { server, file }),
  panelSetIcon: (server: string, png: string) => call<void>("panel_set_icon", { server, png }),
  lanAddress: () => call<string | null>("lan_address"),
  appUpdateStatus: () => call<AppUpdate>("app_update_status"),
  checkAppUpdate: () => call<AppUpdate>("check_app_update"),
  installAppUpdate: () => call<AppUpdate>("install_app_update"),
  setAutoUpdate: (enabled: boolean) => call<AppUpdate>("set_auto_update", { enabled }),
  ackAppUpdate: () => call<void>("ack_app_update"),

  panelStatus: () => call<PanelStatus>("panel_status"),
  panelConnect: () => call<PanelStatus["account"]>("panel_connect"),
  panelDisconnect: () => call<void>("panel_disconnect"),
  panel: <T = any>(method: string, path: string, body?: unknown) =>
    call<T>("panel_request", { method, path, body: body ?? null }),
  consoleOpen: (server: string) => call<void>("console_open", { server }),
  consoleSend: (server: string, command: string) => call<void>("console_send", { server, command }),
  consoleClose: (server: string) => call<void>("console_close", { server }),
};
