// Global reactive app state (Svelte 5 runes).
import { api, on, openUrl, type AppUpdate, type DownloadProgress, type Instance, type McAccount, type McVersion, type PnUser } from "./bridge";

export type Page = "home" | "instances" | "browse" | "servers" | "hosting" | "skins" | "settings";
export type GameState = "launching" | "running";

export interface Toast {
  id: number;
  kind: "info" | "success" | "error";
  text: string;
  action?: { label: string; run: () => void };
}

export interface Confirm {
  title: string;
  text: string;
  ok: string;
  danger?: boolean;
  run: () => void;
  /** Optional extra button (e.g. "Fix problems"). */
  alt?: { label: string; run: () => void };
}

const store = {
  get(k: string) {
    try { return localStorage.getItem(k); } catch { return null; }
  },
  set(k: string, v: string | null) {
    try { v === null ? localStorage.removeItem(k) : localStorage.setItem(k, v); } catch {}
  },
};

export const RELEASES = "https://github.com/PNHost/PN-Launcher/releases";

class AppState {
  page = $state<Page>("home");
  user = $state<PnUser | null>(null);
  booting = $state(true);
  instances = $state<Instance[]>([]);
  versions = $state<McVersion[]>([]);
  toasts = $state<Toast[]>([]);
  confirm = $state<Confirm | null>(null);
  downloads = $state<Record<string, DownloadProgress>>({});
  /** Per-instance game state; absent = not running. */
  games = $state<Record<string, GameState>>({});
  /** Minecraft accounts and the one chosen for playing. */
  accounts = $state<McAccount[]>([]);
  accountName = $state<string | null>(store.get("pn.account"));
  /** Instance preselected when jumping from an instance to Browse. */
  targetInstance = $state<string | null>(null);
  /** Microsoft sign-in dialog open. */
  showMsa = $state(false);
  /** Jump straight to an instance page (e.g. to show a crash report). */
  openInstance = $state<{ id: string; tab: "content" | "console" | "worlds" | "screenshots" | "settings"; crash?: string | null } | null>(null);
  browseKind = $state<import("./pn").ContentKind>("modpacks");
  /** Launcher self-update status. */
  update = $state<AppUpdate | null>(null);

  private nextId = 1;
  private launchTimers: Record<string, ReturnType<typeof setTimeout>> = {};

  get account(): McAccount | null {
    return this.accounts.find((a) => a.name === this.accountName) ?? this.accounts.find((a) => a.active) ?? this.accounts[0] ?? null;
  }

  go(p: Page) {
    this.page = p;
  }

  toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) {
    const id = this.nextId++;
    this.toasts.push({ id, kind, text, action });
    setTimeout(() => this.dismiss(id), kind === "error" ? 8000 : 4500);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  /** Shows an error; download links that turned out to be web pages get an "Open page" action. */
  error(e: unknown) {
    const msg = String((e as any)?.message ?? e);
    if (msg.startsWith("EXTERNAL_PAGE:")) {
      const url = msg.slice("EXTERNAL_PAGE:".length);
      this.toast("This download is hosted on another website.", "info", { label: "Open page", run: () => openUrl(url) });
      return;
    }
    this.toast(msg, "error");
  }

  async refreshInstances() {
    try {
      this.instances = await api.instances();
    } catch (e) {
      this.error(e);
    }
  }

  async refreshAccounts() {
    try {
      this.accounts = await api.mcAccounts();
    } catch {
      this.accounts = [];
    }
  }

  addAccount() {
    this.showMsa = true;
  }

  selectAccount(name: string) {
    this.accountName = name;
    store.set("pn.account", name);
  }

  async loadVersions() {
    if (this.versions.length) return this.versions;
    try {
      this.versions = await api.mcVersions();
    } catch (e) {
      this.error(e);
    }
    return this.versions;
  }

  private setGame(id: string, s: GameState | null) {
    clearTimeout(this.launchTimers[id]);
    if (s) this.games[id] = s;
    else delete this.games[id];
  }

  /** Installs a launcher update now (downloads it first if needed). */
  async updateNow() {
    try {
      this.update = await api.installAppUpdate();
    } catch (e) {
      this.error(e);
    }
  }

  /** Toasts for launcher updates, shown as the background updater moves along. */
  private onUpdate(s: AppUpdate) {
    const prev = this.update;
    this.update = s;
    const changed = prev?.state !== s.state;
    const v = s.version ? `PN Launcher ${s.version}` : "The update";
    if (changed && s.state === "available" && (!s.auto || s.dev)) {
      this.toast(`${v} is available.`, "info", s.dev ? undefined : { label: "Update now", run: () => this.updateNow() });
    } else if (changed && s.state === "downloading") {
      this.toast(`Downloading ${v} in the background…`, "info");
    } else if (changed && s.state === "ready" && !s.error) {
      // Installs right away unless a game or server is running; say so only if it has to wait.
      setTimeout(() => {
        if (this.update?.state === "ready" && !this.update.error) this.toast(`${v} is downloaded. It installs as soon as your game and servers are closed.`, "info");
      }, 20000);
    } else if (changed && s.state === "installing") {
      const linux = navigator.userAgent.includes("Linux");
      this.toast(`Installing ${v}. The launcher restarts in a moment${linux ? " (your system may ask for your password)" : ""}.`, "success");
    } else if (s.error && s.error !== prev?.error && (s.state === "ready" || prev?.state === "downloading" || prev?.state === "installing")) {
      this.toast(s.error, "error", s.state === "ready" ? { label: "Try again", run: () => this.updateNow() } : undefined);
    }
  }

  async boot() {
    on<AppUpdate>("app-update", (s) => this.onUpdate(s));
    api.appUpdateStatus().then((s) => {
      this.update = s;
      if (s.updated_from) {
        this.toast(`Updated to PN Launcher ${s.current}.`, "success", { label: "What's new", run: () => openUrl(`${RELEASES}/tag/v${s.current}`) });
        api.ackAppUpdate().catch(() => {});
      }
    }).catch(() => {});
    on<DownloadProgress>("download-progress", (p) => {
      this.downloads[p.job] = p;
      if (p.stage === "done" || p.stage === "error" || p.stage === "prism")
        setTimeout(() => delete this.downloads[p.job], 2500);
    });
    on<{ id: string; state: string; detail?: string }>("game-state", (g) => {
      if (g.state === "running") {
        const was = this.games[g.id];
        this.setGame(g.id, "running");
        if (was !== "running") this.toast(`${this.nameOf(g.id)} is running`, "success");
      } else if (g.state === "launching") {
        if (this.games[g.id] !== "running") this.setGame(g.id, "launching");
      } else if (g.state === "stopped") {
        this.setGame(g.id, null);
        this.refreshInstances();
        if (g.detail?.startsWith("crash:")) {
          const crash = g.detail.slice(6);
          this.toast(`${this.nameOf(g.id)} crashed.`, "error", {
            label: "View crash report",
            run: () => {
              this.openInstance = { id: g.id, tab: "console", crash };
              this.go("instances");
            },
          });
        }
      }
    });
    try {
      this.user = await api.restore();
    } catch (e) {
      this.error(e);
    }
    this.booting = false;
    if (this.user) {
      this.refreshInstances();
      this.refreshAccounts();
      api.running().then((ids) => ids.forEach((id) => this.setGame(id, "running"))).catch(() => {});
    }
  }

  private nameOf(id: string) {
    return this.instances.find((i) => i.id === id)?.name ?? "Minecraft";
  }

  async login() {
    try {
      this.user = await api.login();
      this.toast(`Welcome, ${this.user.preferred_username ?? "explorer"}!`, "success");
      this.refreshInstances();
      this.refreshAccounts();
    } catch (e) {
      this.error(e);
    }
  }

  async logout() {
    await api.logout().catch((e) => this.error(e));
    this.user = null;
    this.page = "home";
  }

  /** Launch an instance, optionally joining a server. Checks mods first, handles "already running". */
  async launch(inst: Instance, server?: string, restart = false, skipCheck = false) {
    if (inst.loader && !skipCheck && !restart && this.games[inst.id] !== "running") {
      const report = await api.checkMods(inst.id).catch(() => null);
      const errors = report?.issues.filter((i) => i.severity === "error") ?? [];
      if (errors.length) {
        this.confirm = {
          title: `${errors.length} mod problem${errors.length === 1 ? "" : "s"} in ${inst.name}`,
          text: `${errors.slice(0, 3).map((e) => e.message).join(" ")}${errors.length > 3 ? ` …and ${errors.length - 3} more.` : ""} The game will probably fail to start.`,
          ok: "Play anyway",
          danger: true,
          run: () => this.launch(inst, server, restart, true),
          alt: {
            label: "Fix problems",
            run: () => {
              this.openInstance = { id: inst.id, tab: "content" };
              this.go("instances");
            },
          },
        };
        return;
      }
    }
    const profile = this.accounts.length > 1 ? (this.account?.name ?? null) : null;
    try {
      await api.launch(inst.id, { server, profile, restart });
      if (this.games[inst.id] !== "running") this.setGame(inst.id, "launching");
      // If the game never shows up (e.g. a sign-in problem), fall back to "Play".
      this.launchTimers[inst.id] = setTimeout(() => {
        if (this.games[inst.id] === "launching") delete this.games[inst.id];
      }, 4 * 60_000);
      this.toast(server ? `Launching ${inst.name} → ${server}` : `Launching ${inst.name}`, "success");
    } catch (e) {
      if (String(e).includes("ALREADY_RUNNING")) {
        this.setGame(inst.id, "running");
        if (server) {
          this.confirm = {
            title: `${inst.name} is already running`,
            text: `Restart the game and join ${server}? Anything not saved in your current world since the last autosave may be lost.`,
            ok: "Restart & join",
            run: () => this.launch(inst, server, true),
          };
        } else {
          this.toast(`${inst.name} is already running.`, "info");
        }
        return;
      }
      this.error(e);
    }
  }

  stop(inst: Instance) {
    this.confirm = {
      title: `Stop ${inst.name}?`,
      text: "This closes the game straight away, like closing its window. Progress since the last autosave may be lost.",
      ok: "Stop game",
      danger: true,
      run: async () => {
        try {
          await api.stop(inst.id);
          this.toast(`Stopping ${inst.name}…`, "info");
        } catch (e) {
          this.error(e);
        }
      },
    };
  }
}

export const app = new AppState();
