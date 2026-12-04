// Every vanilla server.properties key with a friendly label, type and default, plus reading/writing
// the file (Java properties escaping) for servers on this PC and on the Planet Nation panel.
import { api } from "./bridge";
import { panelCall, type PluginTarget } from "./plugins";

export type PropType = "bool" | "int" | "text" | "enum" | "secret";
export interface PropDef {
  key: string;
  label: string;
  type: PropType;
  def: string;
  help: string;
  group: string;
  options?: [string, string][];
  min?: number;
  max?: number;
}

export const GROUPS = ["General", "Gameplay", "World", "Players & safety", "Performance", "Resource pack", "Remote access"] as const;

const P = (group: string, key: string, label: string, type: PropType, def: string, help: string, extra: Partial<PropDef> = {}): PropDef =>
  ({ group, key, label, type, def, help, ...extra });
const LEVELS: [string, string][] = [["1", "1 · bypass spawn protection"], ["2", "2 · cheat commands"], ["3", "3 · player management"], ["4", "4 · everything"]];

export const SCHEMA: PropDef[] = [
  P("General", "motd", "Message of the day", "text", "A Minecraft Server", "Shown under the server name in the multiplayer list. Use § or & codes for colours."),
  P("General", "server-port", "Port", "int", "25565", "The port players connect to.", { min: 1, max: 65535 }),
  P("General", "max-players", "Max players", "int", "20", "How many players can be online at once.", { min: 0, max: 2147483647 }),
  P("General", "online-mode", "Online mode", "bool", "true", "Check players against Microsoft accounts. Turn off only behind a proxy that checks them."),
  P("General", "white-list", "Whitelist", "bool", "false", "Only players on the whitelist can join (/whitelist add <name>)."),
  P("General", "enforce-whitelist", "Enforce whitelist", "bool", "false", "Kick online players who aren't on the whitelist when it's reloaded."),
  P("General", "enable-status", "Show in server list", "bool", "true", "Answer server list pings. Off makes the server look offline in the list."),
  P("General", "hide-online-players", "Hide player list", "bool", "false", "Don't show who's online when hovering the player count."),
  P("General", "server-ip", "Bind address", "text", "", "Leave empty to accept connections on every network address."),

  P("Gameplay", "gamemode", "Game mode", "enum", "survival", "Default game mode for new players.", { options: [["survival", "Survival"], ["creative", "Creative"], ["adventure", "Adventure"], ["spectator", "Spectator"]] }),
  P("Gameplay", "force-gamemode", "Force game mode", "bool", "false", "Put players in the default game mode every time they join."),
  P("Gameplay", "difficulty", "Difficulty", "enum", "easy", "", { options: [["peaceful", "Peaceful"], ["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"]] }),
  P("Gameplay", "hardcore", "Hardcore", "bool", "false", "Hard difficulty, and players become spectators when they die."),
  P("Gameplay", "pvp", "PvP", "bool", "true", "Players can hurt each other."),
  P("Gameplay", "allow-flight", "Allow flight", "bool", "false", "Don't kick players for flying (needed by some mods and plugins)."),
  P("Gameplay", "allow-nether", "Nether", "bool", "true", "Players can travel to the Nether."),
  P("Gameplay", "spawn-monsters", "Monsters", "bool", "true", "Hostile mobs spawn."),
  P("Gameplay", "spawn-animals", "Animals", "bool", "true", "Animals spawn (before 1.21.2)."),
  P("Gameplay", "spawn-npcs", "Villagers", "bool", "true", "Villagers spawn."),
  P("Gameplay", "spawn-protection", "Spawn protection", "int", "16", "Radius around spawn that only operators can build in. 0 turns it off.", { min: 0, max: 29999984 }),
  P("Gameplay", "enable-command-block", "Command blocks", "bool", "false", "Command blocks work."),
  P("Gameplay", "player-idle-timeout", "Idle kick (minutes)", "int", "0", "Kick players who are idle this long. 0 never kicks.", { min: 0, max: 2147483647 }),

  P("World", "level-name", "World folder", "text", "world", "The folder the world is loaded from (and created in)."),
  P("World", "level-seed", "Seed", "text", "", "Seed for a new world. Empty picks a random one."),
  P("World", "level-type", "World type", "enum", "minecraft:normal", "Only used when the world is first created.", { options: [["minecraft:normal", "Normal"], ["minecraft:flat", "Superflat"], ["minecraft:large_biomes", "Large biomes"], ["minecraft:amplified", "Amplified"], ["minecraft:single_biome_surface", "Single biome"]] }),
  P("World", "generate-structures", "Structures", "bool", "true", "Villages, temples and other structures generate."),
  P("World", "generator-settings", "Generator settings", "text", "{}", "JSON for Superflat and Single biome worlds."),
  P("World", "max-world-size", "World border radius", "int", "29999984", "Largest possible world border, in blocks.", { min: 1, max: 29999984 }),
  P("World", "initial-enabled-packs", "Enabled datapacks", "text", "vanilla", "Datapacks turned on when the world is created, comma separated."),
  P("World", "initial-disabled-packs", "Disabled datapacks", "text", "", "Datapacks not turned on automatically when the world is created."),

  P("Players & safety", "op-permission-level", "Operator level", "enum", "4", "What /op gives players.", { options: LEVELS }),
  P("Players & safety", "function-permission-level", "Function level", "enum", "2", "Permission level that datapack functions run with.", { options: LEVELS }),
  P("Players & safety", "broadcast-console-to-ops", "Show console commands to ops", "bool", "true", ""),
  P("Players & safety", "broadcast-rcon-to-ops", "Show RCON commands to ops", "bool", "true", ""),
  P("Players & safety", "enforce-secure-profile", "Require signed chat", "bool", "true", "Players need a Mojang-signed key to chat."),
  P("Players & safety", "prevent-proxy-connections", "Block VPN mismatches", "bool", "false", "Kick players whose connection comes from a different address than their login."),
  P("Players & safety", "log-ips", "Log IP addresses", "bool", "true", "Write players' IP addresses to the log when they join."),
  P("Players & safety", "accepts-transfers", "Accept transfers", "bool", "false", "Players can be sent here from another server with /transfer."),
  P("Players & safety", "text-filtering-config", "Text filter config", "text", "", ""),
  P("Players & safety", "text-filtering-version", "Text filter version", "int", "0", "", { min: 0, max: 1 }),

  P("Performance", "view-distance", "View distance", "int", "10", "Chunks sent to players in each direction.", { min: 3, max: 32 }),
  P("Performance", "simulation-distance", "Simulation distance", "int", "10", "Chunks around players where mobs, crops and redstone run.", { min: 3, max: 32 }),
  P("Performance", "entity-broadcast-range-percentage", "Entity view range %", "int", "100", "How far away players see entities, as a percentage.", { min: 10, max: 1000 }),
  P("Performance", "max-tick-time", "Watchdog (ms)", "int", "60000", "Stop the server if one tick takes longer. -1 turns the watchdog off.", { min: -1, max: 2147483647 }),
  P("Performance", "pause-when-empty-seconds", "Pause when empty (s)", "int", "60", "Pause the world this many seconds after the last player leaves. 0 never pauses.", { min: 0, max: 2147483647 }),
  P("Performance", "network-compression-threshold", "Compression threshold", "int", "256", "Compress packets bigger than this many bytes. -1 turns it off.", { min: -1, max: 2147483647 }),
  P("Performance", "rate-limit", "Packet rate limit", "int", "0", "Kick players who send more packets per second. 0 means no limit.", { min: 0, max: 2147483647 }),
  P("Performance", "max-chained-neighbor-updates", "Chained block updates", "int", "1000000", "Limit on consecutive block updates before skipping the rest.", { min: -1, max: 2147483647 }),
  P("Performance", "sync-chunk-writes", "Sync chunk writes", "bool", "true", "Safer saving, slower on some disks."),
  P("Performance", "use-native-transport", "Native networking", "bool", "true", "Faster networking on Linux."),
  P("Performance", "region-file-compression", "Region compression", "enum", "deflate", "How world files are compressed.", { options: [["deflate", "Deflate"], ["lz4", "LZ4 (faster, bigger)"], ["none", "None"]] }),

  P("Resource pack", "resource-pack", "Pack URL", "text", "", "Direct download link to a resource pack zip."),
  P("Resource pack", "resource-pack-sha1", "Pack SHA-1", "text", "", "Lets players' games check and cache the pack."),
  P("Resource pack", "resource-pack-id", "Pack ID", "text", "", "UUID that identifies the pack."),
  P("Resource pack", "resource-pack-prompt", "Prompt message", "text", "", "Shown when players are asked to download the pack."),
  P("Resource pack", "require-resource-pack", "Require pack", "bool", "false", "Disconnect players who decline the pack."),

  P("Remote access", "enable-rcon", "RCON", "bool", "false", "Remote console access over the network. Use a strong password."),
  P("Remote access", "rcon.port", "RCON port", "int", "25575", "", { min: 1, max: 65535 }),
  P("Remote access", "rcon.password", "RCON password", "secret", "", ""),
  P("Remote access", "broadcast-rcon-to-ops", "Show RCON commands to ops", "bool", "true", ""),
  P("Remote access", "enable-query", "Query", "bool", "false", "Answer GameSpy4 query requests (used by some server lists)."),
  P("Remote access", "query.port", "Query port", "int", "25565", "", { min: 1, max: 65535 }),
  P("Remote access", "enable-jmx-monitoring", "JMX monitoring", "bool", "false", "Expose tick time metrics over Java JMX."),
  P("Remote access", "bug-report-link", "Bug report link", "text", "", "Link shown to players in the game's report-a-bug screen."),
].filter((p, i, all) => all.findIndex((q) => q.key === p.key) === i);

// ---- Java .properties escaping ----

export function unescapeProp(v: string) {
  return v.replace(/\\(u[0-9a-fA-F]{4}|.)/g, (_, c: string) =>
    c.length === 5 ? String.fromCharCode(parseInt(c.slice(1), 16)) : c === "t" ? "\t" : c === "n" ? "\n" : c === "r" ? "\r" : c === "f" ? "\f" : c);
}
export function escapeProp(v: string) {
  let out = "";
  // UTF-16 code units, so emoji become the surrogate pair \uD83D\uDE00 that Java expects.
  for (let i = 0; i < v.length; i++) {
    const ch = v[i];
    const c = v.charCodeAt(i);
    if (ch === "\\") out += "\\\\";
    else if (ch === "\n") out += "\\n";
    else if (ch === "\r") out += "\\r";
    else if (ch === "\t") out += "\\t";
    else if (c < 0x20 || c > 0x7e) out += "\\u" + c.toString(16).padStart(4, "0");
    else out += ch;
  }
  return out.startsWith(" ") ? "\\" + out : out;
}

function splitLine(line: string): [string, string] | null {
  const t = line.trimStart();
  if (!t || t.startsWith("#") || t.startsWith("!")) return null;
  const m = /^((?:\\.|[^=:\s\\])+)\s*[=:\s]\s*(.*)$/.exec(t) ?? /^((?:\\.|[^=:\s\\])+)$/.exec(t);
  return m ? [unescapeProp(m[1]), unescapeProp(m[2] ?? "")] : null;
}

/** Key → value (unescaped) in file order. */
export function parseProps(text: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const l of text.split(/\r?\n/)) {
    const kv = splitLine(l);
    if (kv) out.set(kv[0], kv[1]);
  }
  return out;
}

/** Applies changed values to the file text, keeping comments, order and untouched lines exactly as they were. */
export function applyProps(text: string, changes: Record<string, string>): string {
  const left = new Map(Object.entries(changes));
  const lines = text ? text.split(/\r?\n/) : [];
  if (lines.length && lines[lines.length - 1] === "") lines.pop();
  const out = lines.map((l) => {
    const kv = splitLine(l);
    if (!kv || !left.has(kv[0])) return l;
    const v = left.get(kv[0])!;
    left.delete(kv[0]);
    return `${kv[0]}=${escapeProp(v)}`;
  });
  for (const [k, v] of left) if (k && !/[=:\s#!\\]/.test(k)) out.push(`${k}=${escapeProp(v)}`);
  return out.join("\n") + "\n";
}

// ---- server files on this PC or the panel ----

const notFound = (e: unknown) => /not found|404|does not exist|could not be found/i.test(String(e));

export async function readProps(t: PluginTarget): Promise<string | null> {
  if (t.kind === "local") return api.serverProperties(t.id);
  try {
    const r = await panelCall<unknown>("GET", `/api/client/servers/${t.id}/files/contents?file=${encodeURIComponent("/server.properties")}`);
    return typeof r === "string" ? r : r == null ? "" : JSON.stringify(r);
  } catch (e) {
    if (notFound(e)) return null;
    throw e;
  }
}

export async function writeProps(t: PluginTarget, text: string) {
  if (t.kind === "local") return api.saveServerProperties(t.id, text);
  try {
    await api.panelWriteFile(t.id, "/server.properties", text);
  } catch (e) {
    if (!String(e).includes("Not connected to the game panel")) throw e;
    await api.panelConnect();
    await api.panelWriteFile(t.id, "/server.properties", text);
  }
}

/** The server icon as base64 PNG, or null. */
export async function readIcon(t: PluginTarget): Promise<string | null> {
  if (t.kind === "local") return api.serverIcon(t.id);
  try {
    return await api.panelReadFileBase64(t.id, "/server-icon.png");
  } catch (e) {
    if (notFound(e)) return null;
    throw e;
  }
}

export async function writeIcon(t: PluginTarget, png: string | null) {
  if (t.kind === "local") return api.setServerIcon(t.id, png);
  if (png) return api.panelSetIcon(t.id, png);
  await panelCall("POST", `/api/client/servers/${t.id}/files/delete`, { root: "/", files: ["server-icon.png"] });
}

/** Crops an image file to a square from the middle and scales it to the 64×64 PNG Minecraft wants (base64). */
export async function toServerIcon(file: Blob): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.src = url;
    await img.decode().catch(() => { throw new Error("That file isn't an image the launcher can read."); });
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const c = document.createElement("canvas");
    c.width = c.height = 64;
    const g = c.getContext("2d")!;
    // Small pixel art is scaled up without blurring; bigger pictures are scaled down smoothly.
    g.imageSmoothingEnabled = side > 64;
    g.imageSmoothingQuality = "high";
    g.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, 64, 64);
    return c.toDataURL("image/png").split(",")[1];
  } finally {
    URL.revokeObjectURL(url);
  }
}
