import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// iOS WebKit fires its own pinch events and may ignore the viewport limits;
// cancel them so the app never zooms.
for (const type of ["gesturestart", "gesturechange"]) {
  document.addEventListener(type, (e) => e.preventDefault(), { passive: false });
}

const target = document.getElementById("app");
if (!target) throw new Error("missing #app");

export default mount(App, { target });
