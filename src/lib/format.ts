// Small, dependency-free formatting helpers (all output is escaped / safe for {@html}).

export const esc = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

export function bytes(n?: number | null) {
  if (n == null || isNaN(n)) return "—";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(n < 10 && i > 0 ? 1 : 0)} ${u[i]}`;
}

export function compact(n?: number | null) {
  if (n == null) return "0";
  return Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 }).format(n);
}

export function duration(seconds?: number | null) {
  if (!seconds) return "Never played";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h ? `${h}h ${m}m played` : `${m}m played`;
}

export function uptime(ms?: number) {
  if (!ms) return "—";
  const s = Math.floor(ms / 1000);
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m ${s % 60}s`;
}

export function ago(ts?: number | string | null) {
  if (!ts) return "";
  const t = typeof ts === "number" ? ts : Date.parse(ts.replace(" ", "T") + (ts.includes("Z") ? "" : "Z"));
  const s = (Date.now() - t) / 1000;
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)}m ago`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
  if (s < 86400 * 30) return `${Math.floor(s / 86400)}d ago`;
  return new Date(t).toLocaleDateString();
}

// ---- Minecraft colour codes (&a / §a) → HTML ----
const MC: Record<string, string> = {
  "0": "#000000", "1": "#0000AA", "2": "#00AA00", "3": "#00AAAA", "4": "#AA0000", "5": "#AA00AA", "6": "#FFAA00", "7": "#AAAAAA",
  "8": "#555555", "9": "#5555FF", a: "#55FF55", b: "#55FFFF", c: "#FF5555", d: "#FF55FF", e: "#FFFF55", f: "#FFFFFF",
};
export function motd(text?: string | null) {
  if (!text) return "";
  let out = "", color = "", bold = false, italic = false, under = false, strike = false;
  const parts = text.split(/[&§]([0-9a-fk-orx])/i);
  for (let i = 0; i < parts.length; i++) {
    if (i % 2 === 1) {
      const c = parts[i].toLowerCase();
      if (MC[c]) { color = MC[c]; bold = italic = under = strike = false; }
      else if (c === "l") bold = true;
      else if (c === "o") italic = true;
      else if (c === "n") under = true;
      else if (c === "m") strike = true;
      else if (c === "r") { color = ""; bold = italic = under = strike = false; }
      continue;
    }
    if (!parts[i]) continue;
    const style = [
      color && `color:${color}`, bold && "font-weight:700", italic && "font-style:italic",
      (under || strike) && `text-decoration:${under ? "underline" : ""} ${strike ? "line-through" : ""}`,
    ].filter(Boolean).join(";");
    out += `<span style="${style}">${esc(parts[i]).replace(/\n/g, "<br>")}</span>`;
  }
  return out;
}

// ---- ANSI (console) → HTML ----
const ANSI: Record<number, string> = {
  30: "#4b5563", 31: "#f87171", 32: "#4ade80", 33: "#facc15", 34: "#60a5fa", 35: "#e879f9", 36: "#22d3ee", 37: "#e5e7eb",
  90: "#9ca3af", 91: "#fca5a5", 92: "#86efac", 93: "#fde047", 94: "#93c5fd", 95: "#f0abfc", 96: "#67e8f9", 97: "#ffffff",
};
export function ansi(line: string) {
  let out = "", open = false;
  const parts = line.split(/\x1b\[([0-9;]*)m/); // even = text, odd = SGR codes
  parts.forEach((part, i) => {
    if (i % 2 === 0) {
      out += esc(part.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, ""));
      return;
    }
    if (open) { out += "</span>"; open = false; }
    const codes = part.split(";").map(Number);
    const col = codes.map((c) => ANSI[c]).find(Boolean);
    const bold = codes.includes(1);
    if (col || bold) { out += `<span style="${col ? `color:${col};` : ""}${bold ? "font-weight:700" : ""}">`; open = true; }
  });
  return open ? out + "</span>" : out;
}

// ---- tiny safe Markdown (escape first, then format) ----
export function markdown(src?: string | null) {
  if (!src) return "";
  const lines = esc(src).split(/\r?\n/);
  let html = "", inList = false, inCode = false;
  const inline = (s: string) =>
    s
      .replace(/`([^`]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>")
      .replace(/!\[([^\]]*)\]\((https:\/\/[^)\s]+)\)/g, '<img alt="$1" src="$2" loading="lazy">')
      .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2" data-external>$1</a>');
  for (const raw of lines) {
    const l = raw.trimEnd();
    if (l.startsWith("```")) { html += inCode ? "</code></pre>" : "<pre><code>"; inCode = !inCode; continue; }
    if (inCode) { html += l + "\n"; continue; }
    const li = l.match(/^\s*[-*+]\s+(.*)/);
    if (li) { if (!inList) { html += "<ul>"; inList = true; } html += `<li>${inline(li[1])}</li>`; continue; }
    if (inList) { html += "</ul>"; inList = false; }
    const h = l.match(/^(#{1,4})\s+(.*)/);
    if (h) { const n = Math.min(h[1].length + 1, 5); html += `<h${n}>${inline(h[2])}</h${n}>`; continue; }
    if (!l.trim()) { html += ""; continue; }
    html += `<p>${inline(l)}</p>`;
  }
  if (inList) html += "</ul>";
  if (inCode) html += "</code></pre>";
  return html;
}

/** Extra defence for HTML that already comes sanitised from the API (changelogs). */
export function sanitize(html: string) {
  const doc = new DOMParser().parseFromString(html, "text/html");
  doc.querySelectorAll("script,style,iframe,object,embed,form,link,meta").forEach((n) => n.remove());
  doc.querySelectorAll("*").forEach((el) => {
    for (const a of [...el.attributes]) {
      if (a.name.startsWith("on") || (["href", "src"].includes(a.name) && !/^https?:/i.test(a.value))) el.removeAttribute(a.name);
    }
    if (el.tagName === "A") el.setAttribute("data-external", "");
  });
  return doc.body.innerHTML;
}

export const LOADER_LABEL: Record<string, string> = {
  fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge", babric: "Babric", javaagent: "Java agent",
  iris: "Iris", optifine: "OptiFine", oculus: "Oculus", canvas: "Canvas", vanilla: "Vanilla",
};
