import { render } from "preact";
import { App } from "./App";
import { watchTheme } from "./core/theme";
import { watchAccent } from "./core/winaccent";
import { language } from "./i18n/i18n";
import { Sound } from "./core/sound";
import "./style.css";

document.documentElement.lang = language();
watchTheme();
watchAccent();

// An app, not a web page: no "Save image as" or "Copy image" on right click
// (text fields keep theirs, for copy and paste), and pictures don't drag.
document.addEventListener("contextmenu", (e) => {
  if (!(e.target as HTMLElement | null)?.closest?.("input, textarea, [contenteditable='true']")) e.preventDefault();
});
document.addEventListener("dragstart", (e) => {
  if ((e.target as HTMLElement | null)?.closest?.("img, canvas, svg")) e.preventDefault();
});
void Sound.preload();
render(<App />, document.getElementById("app")!);
