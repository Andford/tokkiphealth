// "Windows' colour": Healthy PC grows its scheme from the accent colour
// picked in Windows, and keeps up when it changes there (checked when the
// window gets focus, and every minute). Picking any other colour turns it off.
// Kept apart from theme.ts, which is copied from Tokkip PC.

import { accentColor } from "./api";
import { loadTheme, saveTheme } from "./theme";

const KEY = "tokkip.healthy.windowsAccent";

export function followsWindows(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

export async function syncAccent(): Promise<void> {
  if (!followsWindows()) return;
  const hex = await accentColor().catch(() => null);
  const prefs = loadTheme();
  if (hex && prefs.seed.toLowerCase() !== hex.toLowerCase()) saveTheme({ ...prefs, seed: hex });
}

export async function followWindows(on: boolean): Promise<void> {
  try {
    if (on) localStorage.setItem(KEY, "1");
    else localStorage.removeItem(KEY);
  } catch {
    /* not kept */
  }
  if (on) await syncAccent();
}

export function watchAccent(): void {
  void syncAccent();
  window.addEventListener("focus", () => void syncAccent());
  window.setInterval(() => void syncAccent(), 60_000);
}
