import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";

// Links rendered from content descriptions open in the system browser, never inside the launcher.
document.addEventListener("click", async (e) => {
  const a = (e.target as HTMLElement)?.closest?.("a[data-external], a[target=_blank]") as HTMLAnchorElement | null;
  if (!a) return;
  e.preventDefault();
  const { openUrl } = await import("./lib/bridge");
  openUrl(a.href);
});

export default mount(App, { target: document.getElementById("app")! });
