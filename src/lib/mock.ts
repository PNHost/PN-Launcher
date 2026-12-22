// Browser-preview mock of the Rust backend (used only when not running inside Tauri).
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let signedIn = false;
let activeCape: string | null = "c1";
const running = new Set<string>();
const listeners: Record<string, ((p: any) => void)[]> = {};
export function mockListen(event: string, cb: (p: any) => void) {
  (listeners[event] ??= []).push(cb);
  return () => { listeners[event] = listeners[event].filter((x) => x !== cb); };
}
function emitMock(event: string, payload: unknown) {
  for (const cb of listeners[event] ?? []) cb(payload);
}
let panel = false;
const instances = [
  { id: "survival-1-21", name: "Survival 1.21.4", mc_version: "1.21.4", icon_key: "grass", last_launch: Date.now() - 3600e3, total_played: 182340, path: "/demo/survival" },
  { id: "fabric-opti", name: "Fabric + Sodium", mc_version: "1.21.4", loader: "fabric", loader_version: "0.16.9", last_launch: Date.now() - 86400e3 * 2, total_played: 40210, path: "/demo/fabric" },
  { id: "all-the-tech", name: "Tech Reborn Expanded", mc_version: "1.20.1", loader: "forge", loader_version: "47.3.0", last_launch: Date.now() - 86400e3 * 9, total_played: 9000, path: "/demo/tech" },
  { id: "beta-173", name: "Beta 1.7.3 Nostalgia", mc_version: "b1.7.3", path: "/demo/beta" },
];

const versions = [
  ...["26.3", "26.2", "26.1.2", "1.21.11", "1.21.4", "1.21.3", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.19.2", "1.18.2", "1.17.1", "1.16.5", "1.12.2", "1.8.9", "1.7.10"].map((v, i) => ({ version: v, type: "release", recommended: i === 0 })),
  ...["26.4-snapshot-6", "25w14a"].map((v) => ({ version: v, type: "snapshot" })),
  ...["b1.7.3", "b1.8.1"].map((v) => ({ version: v, type: "old_beta" })),
  ...["a1.2.6", "a1.0.4"].map((v) => ({ version: v, type: "old_alpha" })),
];

const servers = [
  { attributes: { identifier: "1a7ce997", name: "Planet SMP", description: "Main survival world", node: "Ord-1", status: null, limits: { memory: 8192, disk: 40960, cpu: 300 }, relationships: { allocations: { data: [{ attributes: { ip: "play.planetnation.org", ip_alias: null, port: 25565, is_default: true } }] } } } },
  { attributes: { identifier: "5b2f10c3", name: "Creative Build Server", description: "Plots & WorldEdit", node: "Ord-1", status: null, limits: { memory: 4096, disk: 20480, cpu: 200 }, relationships: { allocations: { data: [{ attributes: { ip: "build.planetnation.org", ip_alias: null, port: 25566, is_default: true } }] } } } },
];

const localServers: any[] = [
  { id: "survival", name: "Survival with friends", kind: "paper", mc_version: "1.21.4", loader_version: "232", memory_mb: 4096, port: 25565, java_major: 21, created: Date.now() - 86400e3, launch: "jar:server.jar", path: "/demo/servers/survival", state: "stopped" },
  { id: "modded", name: "Fabric test server", kind: "fabric", mc_version: "26.3", loader_version: "0.17.3", memory_mb: 6144, port: 25566, java_major: 25, created: Date.now() - 3600e3, launch: "jar:fabric-server-launch.jar", path: "/demo/servers/modded", state: "stopped" },
];
const localLogs: Record<string, string[]> = {};
const localPlugins: Record<string, { file: string; size: number; enabled: boolean }[]> = { survival: [{ file: "EssentialsX-2.21.0.jar", size: 1250000, enabled: true }] };
const localProps: Record<string, string> = {};
const mockPlayers: Record<string, any> = {};
const mockUpdate: any = { current: "0.1.15", auto: true, state: "idle", version: null, notes: null, progress: null, error: null, last_check: null, updated_from: null, dev: false };
const localIcons: Record<string, string | null> = {};
const localBackups: Record<string, { file: string; size: number; created: number }[]> = {};
function mockLine(id: string, line: string) {
  (localLogs[id] ??= []).push(line);
  emitMock("local-server", { id, line });
}
function mockState(id: string, state: string) {
  const s = localServers.find((x) => x.id === id);
  if (s) s.state = state;
  emitMock("local-server-state", { id, state });
}

export async function mockInvoke(cmd: string, args: any = {}): Promise<unknown> {
  await wait(250 + Math.random() * 300);
  switch (cmd) {
    case "pn_restore":
      return signedIn ? { sub: "4", preferred_username: "Jedijon", name: "Jedijon", email: "player@example.com", email_verified: true } : null;
    case "pn_login":
      await wait(900);
      signedIn = true;
      return { sub: "4", preferred_username: "Jedijon", name: "Jedijon", email: "player@example.com", email_verified: true };
    case "pn_logout":
      signedIn = false;
      panel = false;
      return null;
    case "prism_info":
      return { found: true, kind: "flatpak", path: "org.prismlauncher.PrismLauncher", data_dir: "~/.local/share/PNLauncher/prism" };
    case "mc_accounts":
      return [
        { name: "Jedijon", uuid: "853c80ef3c3749fdaa49938b674adae6", type: "MSA", active: true, session_valid: true },
        { name: "jeb_", uuid: "853c80ef3c3749fdaa49938b674adae7", type: "MSA", active: false, session_valid: true },
      ];
    case "mc_profile":
    case "mc_skin_upload":
    case "mc_skin_url":
    case "mc_skin_reset":
    case "mc_cape":
      if (cmd !== "mc_profile") await wait(700);
      if (cmd === "mc_cape") activeCape = args.capeId ?? null;
      return {
        id: args.uuid, name: "Jedijon",
        skins: [{ id: "s1", state: "ACTIVE", url: "https://planetnation.org/api/skin/skin/jeb_.png", variant: "CLASSIC" }],
        capes: [
          { id: "c1", state: activeCape === "c1" ? "ACTIVE" : "INACTIVE", url: "https://planetnation.org/api/skin/cape/jeb_.png", alias: "Migrator" },
          { id: "c2", state: activeCape === "c2" ? "ACTIVE" : "INACTIVE", url: "https://planetnation.org/api/skin/cape/jeb_.png", alias: "Vanilla" },
        ],
      };
    case "running_instances":
      return [...running];
    case "stop_instance":
      running.delete(args.id);
      setTimeout(() => emitMock("game-state", { id: args.id, state: "stopped" }), 600);
      return null;
    case "game_log": {
      const log = [
        "[18:32:01] [main/INFO]: Loading Minecraft 1.21.4 with Fabric Loader 0.16.9",
        "[18:32:02] [main/INFO]: Loading 4 mods:",
        "[18:32:03] [Render thread/INFO]: Backend library: LWJGL version 3.3.3",
        "[18:32:04] [Render thread/WARN]: Missing sound for event: minecraft:item.goat_horn.play",
        "[18:32:06] [Render thread/INFO]: Reloading ResourceManager: vanilla, fabric",
        "[18:32:09] [Server thread/INFO]: Preparing spawn area: 84%",
        "[18:32:10] [Render thread/ERROR]: Failed to load texture minecraft:textures/entity/example.png",
        "[18:32:12] [Render thread/INFO]: Connecting to mc.hypixel.net, 25565",
      ].join("\n") + "\n";
      return args.offset > 0 ? { text: "", offset: args.offset, reset: false } : { text: log, offset: log.length, reset: false };
    }
    case "list_logs":
      return [
        { name: "crash-2026-12-02_18.40.11-client.txt", kind: "crash", size: 18200, modified: Date.now() - 3600e3 },
        { name: "latest.log", kind: "log", size: 84000, modified: Date.now() },
        { name: "2026-12-01-1.log.gz", kind: "log", size: 12000, modified: Date.now() - 86400e3 },
      ];
    case "read_log":
      return args.kind === "crash" ? "---- Minecraft Crash Report ----\n// Uh... Did I do that?\n\nDescription: Unexpected error\n\njava.lang.NullPointerException: example\n\tat net.minecraft.client.Example.tick(Example.java:42)" : "[old log]";
    case "list_worlds":
      return [{ folder: "New World", modified: Date.now() - 7200e3, size: 48e6, icon: null }, { folder: "Skyblock", modified: Date.now() - 86400e3 * 3, size: 12e6, icon: null }];
    case "list_screenshots":
      return [];
    case "get_global_settings":
      return { min_mem: 512, max_mem: 4096, jvm_args: "", width: 854, height: 480, maximized: false, system_mem: 65536 };
    case "get_instance_settings":
      return { override_memory: false, min_mem: 512, max_mem: 4096, override_java_args: false, jvm_args: "", override_window: false, width: 854, height: 480, maximized: false };
    case "msa_start":
      setTimeout(() => emitMock("msa-progress", { stage: "xbox", message: "" }), 3000);
      setTimeout(() => emitMock("msa-progress", { stage: "minecraft", message: "" }), 4200);
      return { user_code: "C4CBNK6B", verification_uri: "https://www.microsoft.com/link", expires_in: 900 };
    case "check_mods":
      await wait(400);
      return args.id === "fabric-opti"
        ? {
            checked: 4,
            mods: [],
            issues: [
              { severity: "error", kind: "missing", file: "iris-fabric-1.8.8+mc1.21.4.jar", mod_name: "Iris", message: "Iris needs sodium (0.6.x), which isn't installed.", needs: "sodium" },
              { severity: "error", kind: "loader", file: "jei-1.21.4-neoforge-20.0.0.4.jar", mod_name: "Just Enough Items", message: "Just Enough Items is a NeoForge mod and won't load in a Fabric instance." },
              { severity: "error", kind: "duplicate", file: "modmenu-7.2.2.jar", mod_name: "Mod Menu", message: "Mod Menu is installed twice (modmenu-13.0.4.jar and modmenu-7.2.2.jar). Keep one.", other_file: "modmenu-13.0.4.jar" },
            ],
          }
        : { checked: 2, mods: [], issues: [] };
    case "list_schematics":
      return [{ file: "Azure Plaza Tree.schem", folder: "config/worldedit/schematics", format: "schem", size: 8100, mod: "WorldEdit" }];
    case "list_datapacks":
      return [{ file: "Terralith.zip", size: 2_400_000, folder: false }];
    case "install_map":
      await wait(1200);
      return args.name;
    case "install_schematic":
      await wait(600);
      return `${args.name}.${args.format}`;
    case "install_datapack":
    case "remove_datapack":
    case "remove_schematic":
      await wait(500);
      return `${args.name ?? ""}.zip`;
    case "upload_log":
      await wait(900);
      return { url: "https://pnlinks.org/p/aB3dE5fG7h", raw_url: "https://pnlinks.org/p/aB3dE5fG7h/raw", truncated: false };
    case "msa_cancel":
    case "msa_remove":
    case "msa_set_default":
    case "msa_refresh":
    case "save_global_settings":
    case "save_instance_settings":
    case "change_instance_version":
    case "set_instance_icon":
    case "clear_instance_icon":
    case "delete_screenshot":
    case "open_game_folder":
      return null;
    case "cf_request":
      throw new Error("CurseForge isn't available yet — the Planet Nation relay isn't installed.");
    case "mc_versions":
      return versions;
    case "loader_versions":
      return ["0.16.9", "0.16.8", "0.16.7", "0.15.11"].map((v, i) => ({ version: v, recommended: i === 0 }));
    case "list_instances":
      return instances;
    case "create_instance": {
      const s = args.spec;
      const inst = { id: s.name.toLowerCase().replace(/\W+/g, "-"), name: s.name, mc_version: s.mc_version, loader: s.loader ?? undefined, loader_version: s.loader_version ?? undefined, path: "/demo/new" };
      instances.unshift(inst as any);
      return inst;
    }
    case "delete_instance":
      instances.splice(instances.findIndex((i) => i.id === args.id), 1);
      return null;
    case "list_instance_content":
      return args.kind === "mods"
        ? [
            { file: "sodium-fabric-0.6.0+mc1.21.4.jar", enabled: true, size: 1203000, raw: "sodium-fabric-0.6.0+mc1.21.4.jar", meta: { name: "Sodium", provider: "modrinth", project_id: "AANobbMI", version_id: "old1", version_number: "mc1.21.4-0.6.0-fabric", hash: "x", hash_format: "sha512" } },
            { file: "iris-fabric-1.8.1+mc1.21.4.jar", enabled: true, size: 2803000, raw: "iris-fabric-1.8.1+mc1.21.4.jar", meta: { name: "Iris Shaders", provider: "modrinth", project_id: "YL57xq9U", version_id: "old2", version_number: "1.8.1+1.21.4-fabric" } },
            { file: "jei-1.21.4-fabric-19.21.jar", enabled: false, size: 1803000, raw: "jei-1.21.4-fabric-19.21.jar.disabled", meta: { name: "Just Enough Items (JEI)", provider: "curseforge", project_id: "238222", version_id: "6000000" } },
            { file: "my-local-mod.jar", enabled: true, size: 40210, raw: "my-local-mod.jar", meta: null },
          ]
        : [];
    case "install_content":
      await wait(1200);
      return "downloaded-file.jar";
    case "install_modpack":
      await wait(1500);
      return { instance: { id: "modpack", name: args.name, mc_version: "1.20.1", loader: "forge", path: "/demo/mp" }, handed_to_prism: false };
    case "panel_status":
      return { connected: panel, url: "https://client.planetnation.org", account: panel ? { username: "jedijon", email: "player@example.com", admin: true } : null };
    case "panel_connect":
      await wait(800);
      panel = true;
      return { username: "jedijon", email: "player@example.com", admin: true };
    case "panel_disconnect":
      panel = false;
      return null;
    case "panel_request": {
      const p: string = args.path;
      if (p === "/api/client" || p.startsWith("/api/client?")) return { data: servers };
      if (p.includes("/files/contents")) return localProps[`panel:${p.split("/")[4]}`] ?? "motd=A Planet Nation server\nserver-port=25565\ngamemode=survival\ndifficulty=normal\nmax-players=20\n";
      if (p.includes("/files/delete") && args.body?.files?.[0] === "server-icon.png") { localIcons[`panel:${p.split("/")[4]}`] = null; return null; }
      if (/\/backups\/[^/]+\/(restore|lock)$/.test(p) || (args.method === "DELETE" && p.includes("/backups/"))) return null;
      if (p.endsWith("/resources"))
        return { attributes: { current_state: p.includes("1a7c") ? "running" : "offline", resources: { memory_bytes: 3.1e9 * Math.random() + 1e9, cpu_absolute: Math.random() * 120, disk_bytes: 12.4e9, network_rx_bytes: 4e8, network_tx_bytes: 9e8, uptime: 7.2e7 } } };
      if (p.includes("/files/list") && p.includes("directory=%2Fplugins"))
        return { data: (localPlugins[p.split("/")[4]] ?? []).map((x) => ({ attributes: { name: x.file, is_file: true, size: x.size, modified_at: new Date().toISOString() } })) };
      if (p.endsWith("/startup")) return { data: [{ attributes: { env_variable: "MINECRAFT_VERSION", server_value: "1.21.4", default_value: "latest" } }] };
      if (p.includes("include=egg")) return { attributes: { relationships: { egg: { attributes: { name: "Paper" } } } } };
      if (p.includes("/files/delete") || p.includes("/files/rename")) {
        const id = p.split("/")[4];
        const body = args.body;
        if (p.includes("delete")) localPlugins[id] = (localPlugins[id] ?? []).filter((x) => !body.files.includes(x.file));
        else for (const f of body.files) { const x = (localPlugins[id] ?? []).find((y) => y.file === f.from); if (x) x.file = f.to; }
        return null;
      }
      if (p.includes("/files/list"))
        return { data: ["world", "plugins", "logs", "server.properties", "paper.jar", "eula.txt"].map((n, i) => ({ attributes: { name: n, is_file: n.includes("."), size: 1024 * (i + 1) * 77, modified_at: new Date().toISOString() } })) };
      if (p.includes("/backups")) return { data: [{ attributes: { uuid: "b1", name: "Nightly backup", bytes: 1.2e9, created_at: new Date().toISOString(), completed_at: new Date().toISOString(), is_successful: true } }] };
      return { data: [] };
    }
    case "launch_instance":
      if (running.has(args.id) && !args.restart) throw new Error("ALREADY_RUNNING");
      setTimeout(() => emitMock("game-state", { id: args.id, state: "launching" }), 10);
      setTimeout(() => { running.add(args.id); emitMock("game-state", { id: args.id, state: "running" }); }, 2500);
      return null;
    case "console_open":
    case "console_send":
    case "console_close":
    case "open_prism":
    case "open_instance_folder":
    case "rename_instance":
    case "remove_instance_content":
      return null;
    case "toggle_instance_content":
      return args.enabled ? args.file.replace(/\.disabled$/, "") : `${args.file}.disabled`;
    case "server_versions":
      return args.kind === "velocity" ? ["4.3.2-SNAPSHOT", "4.3.1", "3.5.0"] : args.kind === "bungeecord" ? ["build-2111", "build-2110"] : args.kind === "paper" ? ["26.3", "26.2", "26.1.2", "1.21.11", "1.21.4", "1.20.6", "1.20.4", "1.19.4", "1.8.8"] : ["26.3", "1.21.4", "1.20.4", "1.19.4", "1.16.5"];
    case "list_local_servers":
      return localServers.map((x) => ({ ...x }));
    case "create_local_server": {
      const sv = { ...args.spec, id: args.spec.name.toLowerCase().replace(/[^a-z0-9]+/g, "-"), java_major: 21, created: Date.now(), launch: "", path: "/demo/servers/new", state: "installing" };
      delete sv.eula;
      localServers.unshift(sv);
      (async () => {
        mockState(sv.id, "installing");
        for (const l of [`Setting up ${sv.kind} ${sv.mc_version}…`, "Using Java 21 at /usr/bin/java", "Downloading server.jar…"]) { await wait(700); mockLine(sv.id, l); }
        sv.launch = "jar:server.jar";
        mockLine(sv.id, "Server ready. Press Start to run it.");
        mockState(sv.id, "stopped");
      })();
      return { ...sv };
    }
    case "update_local_server": {
      const sv = localServers.find((x) => x.id === args.id);
      Object.assign(sv, { name: args.name, memory_mb: args.memoryMb }, args.port ? { port: args.port } : {});
      return { ...sv };
    }
    case "reinstall_local_server":
      mockState(args.id, "installing");
      setTimeout(() => mockState(args.id, "stopped"), 1500);
      return null;
    case "delete_local_server":
      localServers.splice(localServers.findIndex((x) => x.id === args.id), 1);
      return null;
    case "open_local_server_folder":
      return null;
    case "get_server_properties":
      return localProps[args.id] ?? "#Minecraft server properties\nserver-port=25565\nmotd=\u00a7bA \u00a7lMinecraft\u00a7r server\nmax-players=10\nonline-mode=true\ngamemode=survival\ndifficulty=easy\npvp=true\nwhite-list=false\nview-distance=10\nlevel-seed=\nlevel-type=minecraft\\:normal\nmy-plugin-setting=42\n";
    case "save_server_properties":
      localProps[args.id] = args.text;
      return null;
    case "get_server_icon":
      return localIcons[args.id] ?? null;
    case "set_server_icon":
      localIcons[args.id] = args.png;
      return null;
    case "app_update_status":
      return { ...mockUpdate };
    case "set_auto_update":
      mockUpdate.auto = args.enabled;
      return { ...mockUpdate };
    case "ack_app_update":
      mockUpdate.updated_from = null;
      return null;
    case "check_app_update":
    case "install_app_update": {
      const install = cmd === "install_app_update" || mockUpdate.auto;
      Object.assign(mockUpdate, { state: "checking", error: null });
      emitMock("app-update", { ...mockUpdate });
      await wait(900);
      Object.assign(mockUpdate, { state: "available", version: "0.2.0", notes: "Auto updates, server backups and more.", last_check: Date.now() });
      emitMock("app-update", { ...mockUpdate });
      if (install) {
        for (let p = 0; p <= 1; p += 0.25) { await wait(400); Object.assign(mockUpdate, { state: "downloading", progress: p }); emitMock("app-update", { ...mockUpdate }); }
        Object.assign(mockUpdate, { state: "ready", progress: null });
        emitMock("app-update", { ...mockUpdate });
      }
      return { ...mockUpdate };
    }
    case "server_players": {
      const s = localServers.find((x) => x.id === args.id);
      const d = (mockPlayers[args.id] ??= {
        whitelist_on: false,
        whitelist: [{ name: "Jedijon", uuid: "6a1f2c3d-0000-4000-8000-000000000001" }],
        ops: [{ name: "Jedijon", uuid: "6a1f2c3d-0000-4000-8000-000000000001", level: 4 }],
        banned: [{ name: "Griefer42", uuid: "bad0bad0-0000-4000-8000-000000000042", reason: "Griefing spawn", source: "Server", created: "2026-12-20 18:02:11 +0000", expires: "forever" }],
        banned_ips: [],
        known: [{ name: "Jedijon", uuid: "6a1f2c3d-0000-4000-8000-000000000001" }, { name: "jeb_", uuid: "853c80ef-3c37-49fd-aa49-938b674adae6" }, { name: "Notch", uuid: "069a79f4-44e9-4726-a5be-fca90e38aaf5" }, { name: "Griefer42", uuid: "bad0bad0-0000-4000-8000-000000000042" }],
      });
      const running = s?.state === "running";
      return { running, online: running ? ["Jedijon", "jeb_"] : [], online_mode: true, max_players: 10, ...d };
    }
    case "server_player_action": {
      await wait(400);
      const d = mockPlayers[args.id];
      const t: string = args.target;
      const find = (l: any[]) => l.find((p) => p.name.toLowerCase() === t.toLowerCase());
      const uuid = d.known.find((p: any) => p.name.toLowerCase() === t.toLowerCase())?.uuid ?? crypto.randomUUID();
      const drop = (k: string) => (d[k] = d[k].filter((p: any) => p.name.toLowerCase() !== t.toLowerCase()));
      switch (args.action) {
        case "whitelist_on": d.whitelist_on = true; break;
        case "whitelist_off": d.whitelist_on = false; break;
        case "whitelist_add": if (!find(d.whitelist)) d.whitelist.push({ name: t, uuid }); break;
        case "whitelist_remove": drop("whitelist"); break;
        case "op": if (!find(d.ops)) d.ops.push({ name: t, uuid, level: 4 }); break;
        case "deop": drop("ops"); break;
        case "ban": if (!find(d.banned)) d.banned.push({ name: t, uuid, reason: args.reason ?? "", source: "PN Launcher", created: "2026-12-22 03:00:00 +0000", expires: "forever" }); break;
        case "pardon": drop("banned"); break;
        case "ban_ip": d.banned_ips.push({ name: t, uuid: "", reason: args.reason ?? "", source: "PN Launcher", created: "2026-12-22 03:00:00 +0000", expires: "forever" }); break;
        case "pardon_ip": drop("banned_ips"); break;
        case "kick": break;
      }
      return { message: null };
    }
    case "list_server_backups":
      return localBackups[args.id] ?? [];
    case "create_server_backup": {
      await wait(1500);
      const b = { file: `backup-${Date.now()}.zip`, size: 48e6 + Math.random() * 1e7, created: Date.now() };
      (localBackups[args.id] ??= []).unshift(b);
      return b;
    }
    case "restore_server_backup":
      await wait(900);
      return null;
    case "delete_server_backup":
      localBackups[args.id] = (localBackups[args.id] ?? []).filter((b) => b.file !== args.file);
      return null;
    case "panel_write_file":
      localProps[`panel:${args.server}`] = args.text;
      return null;
    case "panel_read_file_base64":
      return localIcons[`panel:${args.server}`] ?? null;
    case "panel_set_icon":
      localIcons[`panel:${args.server}`] = args.png;
      return null;
    case "get_proxy_config":
      return localProps[`cfg:${args.id}`] ?? 'config-version = "2.7"\nbind = "0.0.0.0:25565"\nmotd = "<#09add3>A Velocity Server"\n\n[servers]\nlobby = "127.0.0.1:30066"\ntry = ["lobby"]\n';
    case "save_proxy_config":
      localProps[`cfg:${args.id}`] = args.text;
      return null;
    case "copy_mods_to_server":
      return { copied: ["fabric-api-0.141.jar", "lithium.jar"], skipped: ["sodium.jar", "iris.jar"] };
    case "start_local_server": {
      const id = args.id;
      localLogs[id] = [];
      mockState(id, "starting");
      (async () => {
        for (const l of ["[Server thread/INFO]: Starting minecraft server version 1.21.4", "[Server thread/INFO]: Loading properties", "[Server thread/INFO]: Preparing level \"world\"", "[Server thread/INFO]: Preparing spawn area: 83%"]) { await wait(500); mockLine(id, l); }
        mockLine(id, '[Server thread/INFO]: Done (4.211s)! For help, type "help"');
        mockState(id, "running");
      })();
      return null;
    }
    case "stop_local_server":
      mockState(args.id, "stopping");
      mockLine(args.id, "[Server thread/INFO]: Stopping server");
      setTimeout(() => { mockLine(args.id, "Server stopped."); mockState(args.id, "stopped"); }, 1200);
      return null;
    case "local_server_command":
      mockLine(args.id, `> ${args.command}`);
      if (args.command === "list") mockLine(args.id, "[Server thread/INFO]: There are 0 of a max of 10 players online:");
      return null;
    case "local_server_log":
      return localLogs[args.id] ?? [];
    case "local_server_stats":
      return Object.fromEntries(localServers.filter((x) => ["starting", "running", "stopping"].includes(x.state)).map((x) => [x.id, { state: x.state, memory: 1.4e9 + Math.random() * 2e8, cpu: 4 + Math.random() * 8, uptime: 120 }]));
    case "install_server_plugin":
    case "panel_install_file":
      await wait(800);
      (localPlugins[args.id ?? args.server] ??= []).push({ file: args.filename, size: 250000, enabled: true });
      return args.filename;
    case "list_server_plugins":
      return localPlugins[args.id] ?? [];
    case "remove_server_plugin":
      localPlugins[args.id] = (localPlugins[args.id] ?? []).filter((p) => p.file !== args.file);
      return null;
    case "toggle_server_plugin": {
      const p = (localPlugins[args.id] ?? []).find((x) => x.file === args.file)!;
      p.enabled = args.enabled;
      p.file = args.enabled ? p.file.replace(/\.disabled$/, "") : `${p.file}.disabled`;
      return p.file;
    }
    case "lan_address":
      return "192.168.1.42";
    default:
      throw new Error(`mock: unknown command ${cmd}`);
  }
}
