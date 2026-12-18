// Healthy PC's own updates: asks GitHub at most once a day (if the person
// leaves it on) and keeps what it found for the banner on Home and the card in
// Settings. Installing is always the person's click.

import { appUpdateCheck, type AppUpdate } from "./api";

const KEY_ON = "tokkip.healthy.updates";
const KEY_LAST = "tokkip.healthy.updates.last";
const KEY_SKIP = "tokkip.healthy.updates.skip";
const DAY = 20 * 3600_000;

let found: AppUpdate | null = null;
const listeners = new Set<(u: AppUpdate | null) => void>();

function get(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function set(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* not kept */
  }
}

export const updatesOn = (): boolean => get(KEY_ON) !== "0";
export function setUpdatesOn(on: boolean) {
  set(KEY_ON, on ? "1" : "0");
}

export function current(): AppUpdate | null {
  return found;
}
export function onUpdate(cb: (u: AppUpdate | null) => void): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}
function publish(u: AppUpdate | null) {
  found = u;
  for (const l of listeners) l(u);
}

/** Asks now. Throws without internet. */
export async function checkNow(): Promise<AppUpdate | null> {
  const u = await appUpdateCheck();
  set(KEY_LAST, String(Date.now()));
  publish(u);
  return u;
}

/** On start: once a day, quietly; nothing happens if it fails. */
export async function checkSometimes() {
  if (!updatesOn()) return;
  if (Date.now() - Number(get(KEY_LAST) ?? 0) < DAY) return;
  await checkNow().catch(() => {});
}

/** "Later" on the banner hides this version on Home (Settings still shows it). */
export function skip(u: AppUpdate) {
  set(KEY_SKIP, u.version);
  publish(found);
}
export const skipped = (u: AppUpdate): boolean => get(KEY_SKIP) === u.version;
