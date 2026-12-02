// Global reactive app state (Svelte 5 runes).
import { api, on, openUrl, type DownloadProgress, type Instance, type McVersion, type PnUser } from "./bridge";

export type Page = "home" | "instances" | "browse" | "servers" | "hosting" | "settings";

export interface Toast {
  id: number;
  kind: "info" | "success" | "error";
  text: string;
  action?: { label: string; run: () => void };
}

class AppState {
  page = $state<Page>("home");
  user = $state<PnUser | null>(null);
  booting = $state(true);
  instances = $state<Instance[]>([]);
  versions = $state<McVersion[]>([]);
  toasts = $state<Toast[]>([]);
  downloads = $state<Record<string, DownloadProgress>>({});
  /** Instance preselected when jumping from an instance to Browse. */
  targetInstance = $state<string | null>(null);
  browseKind = $state<"modpacks" | "mods" | "shaders" | "resourcepacks">("modpacks");

  private nextId = 1;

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

  async loadVersions() {
    if (this.versions.length) return this.versions;
    try {
      this.versions = await api.mcVersions();
    } catch (e) {
      this.error(e);
    }
    return this.versions;
  }

  async boot() {
    on<DownloadProgress>("download-progress", (p) => {
      this.downloads[p.job] = p;
      if (p.stage === "done" || p.stage === "error" || p.stage === "prism")
        setTimeout(() => delete this.downloads[p.job], 2500);
    });
    on<{ id: string; state: string }>("game-state", (g) => {
      if (g.state === "launching") this.toast("Starting Minecraft…", "info");
      if (g.state === "handed-off") this.refreshInstances();
    });
    try {
      this.user = await api.restore();
    } catch (e) {
      this.error(e);
    }
    this.booting = false;
    if (this.user) this.refreshInstances();
  }

  async login() {
    try {
      this.user = await api.login();
      this.toast(`Welcome, ${this.user.preferred_username ?? "explorer"}!`, "success");
      this.refreshInstances();
    } catch (e) {
      this.error(e);
    }
  }

  async logout() {
    await api.logout().catch((e) => this.error(e));
    this.user = null;
    this.page = "home";
  }

  async launch(inst: Instance, server?: string) {
    try {
      await api.launch(inst.id, server);
      this.toast(server ? `Launching ${inst.name} → ${server}` : `Launching ${inst.name}`, "success");
    } catch (e) {
      this.error(e);
    }
  }
}

export const app = new AppState();
