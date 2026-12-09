// Optimizar: Tokkip looks at what slows this PC down and proposes, area by
// area, what to change: startup programs, the power plan and the visual
// effects, Windows services that are safe to turn off here, and a clean with
// the disk's own care. You pick; he applies, keeping what each thing was so
// "Deshacer" puts it back. Used by its page and by the technician mode.

import {
  clean, networkFix, pcInfo, powerGet, powerSet, repairRun, scan, serviceSet, servicesList, startupList, startupSet, visualsGet, visualsSet,
  memoGet, memoSet,
  type PcInfo, type Power, type RuleScan, type Service, type StartupItem, type Visuals,
} from "./api";

// Programs that start with Windows and are rarely needed right away: chat,
// music, game launchers, updaters. Security, sync, drivers and Tokkip stay.
const HEAVY = [
  /discord/i, /spotify/i, /steam/i, /epic ?games|epicgameslauncher/i, /\bteams\b|ms-teams/i, /skype/i, /zoom/i, /whatsapp/i,
  /telegram/i, /ccleaner/i, /u?torrent|bittorrent/i, /adobe ?(gc|arm|creative cloud|updater)|adobegcinvoker|ccxprocess/i,
  /edge.*auto ?launch|microsoftedgeautolaunch/i, /opera (browser )?assistant|opera.*launcher/i, /itunes ?helper/i, /quicktime/i,
  /jusched|java ?update/i, /\borigin\b|ea ?desktop|eadm/i, /battle\.net/i, /ubisoft|uplay/i, /riot ?client/i, /cortana/i,
  /messenger/i, /wallpaper ?engine/i, /lively/i, /googleupdate/i,
];
const KEEP = [
  /security|defender|antivirus|avast|\bavg\b|eset|kaspersky|norton|mcafee|bitdefender|malwarebytes/i,
  /onedrive|dropbox|google ?drive|icloud|mega ?sync/i,
  /realtek|\brtk|nvidia|\bamd\b|radeon|intel|igfx|synaptics|\belan\b|dolby|waves|audio|bluetooth|touchpad|logitech|razer/i,
  /tokkip/i,
];

/** A startup program Tokkip would turn off: on, not essential, and known to slow the start. */
export function isHeavy(item: Pick<StartupItem, "name" | "command" | "enabled">): boolean {
  const text = `${item.name} ${item.command}`;
  return item.enabled && !KEEP.some((r) => r.test(text)) && HEAVY.some((r) => r.test(text));
}

/** What the clean takes on its own: everything but the Recycle Bin (that's the owner's call). */
export function autoClean(rules: RuleScan[]): RuleScan[] {
  return rules.filter((r) => r.id !== "recycle-bin" && r.bytes > 0);
}

const off = (s: Service) => s.start === "disabled";

export interface Review {
  info: PcInfo;
  startup: StartupItem[];
  power: Power;
  visuals: Visuals;
  /** Lighter effects, if this PC would feel the difference. */
  lighter: Visuals | null;
  services: Service[];
  clean: RuleScan[];
}

export type Area = "startup" | "power" | "visuals" | "services" | "clean";

/** Looks at everything; nothing changes. */
export async function review(): Promise<Review> {
  const [info, startup, power, visuals, services, rules] = await Promise.all([
    pcInfo(), startupList().catch(() => []), powerGet(), visualsGet(), servicesList().catch(() => []), scan().catch(() => []),
  ]);
  const ramGb = info.ram / 1024 ** 3;
  const modest = ramGb < 7.5 || info.cores <= 4;
  const light = { animations: false, transparency: false };
  const lighter = modest && (visuals.animations || visuals.transparency) ? light : null;
  return {
    info,
    startup: startup.filter(isHeavy),
    power,
    visuals,
    lighter,
    services: services.filter((s) => s.verdict === "off" && !off(s)),
    clean: autoClean(rules),
  };
}

/** How many changes each area proposes. */
export function proposals(r: Review): Record<Area, number> {
  return {
    startup: r.startup.length,
    power: r.power.suggest ? 1 : 0,
    visuals: r.lighter ? 1 : 0,
    services: r.services.length,
    clean: r.clean.length > 0 ? 1 : 0,
  };
}

/** What was there before, so it can go back. */
export interface Undo {
  at: number;
  power: string | null;
  visuals: Visuals | null;
  startup: string[];
  services: { name: string; was: string }[];
}

export interface Applied {
  startup: number;
  power: boolean;
  visuals: boolean;
  services: number;
  freed: number;
  files: number;
  /** Changes Windows only allows as administrator. */
  needAdmin: number;
}

/**
 * Applies the chosen areas (and, inside them, the chosen startup programs and
 * services), saying which area it's on. Keeps the undo.
 */
export async function apply(
  r: Review,
  areas: Set<Area>,
  pick: { startup: Set<number>; services: Set<string> },
  onArea: (a: Area) => void = () => {},
): Promise<Applied> {
  const undo: Undo = { at: Date.now(), power: null, visuals: null, startup: [], services: [] };
  const done: Applied = { startup: 0, power: false, visuals: false, services: 0, freed: 0, files: 0, needAdmin: 0 };

  if (areas.has("startup")) {
    onArea("startup");
    for (const s of r.startup.filter((s) => pick.startup.has(s.id))) {
      try {
        await startupSet(s.id, false);
        undo.startup.push(s.name);
        done.startup++;
      } catch {
        done.needAdmin++;
      }
    }
  }
  if (areas.has("power") && r.power.suggest) {
    onArea("power");
    try {
      await powerSet(r.power.suggest);
      undo.power = r.power.current;
      done.power = true;
    } catch {
      /* the plan stays */
    }
  }
  if (areas.has("visuals") && r.lighter) {
    onArea("visuals");
    try {
      await visualsSet(r.lighter);
      undo.visuals = r.visuals;
      done.visuals = true;
    } catch {
      /* effects stay */
    }
  }
  if (areas.has("services")) {
    onArea("services");
    for (const s of r.services.filter((s) => pick.services.has(s.name))) {
      try {
        await serviceSet(s, "disabled");
        undo.services.push({ name: s.name, was: s.start });
        done.services++;
      } catch {
        done.needAdmin++;
      }
    }
  }
  // Keep the undo before the clean (which can't be undone, and may take a while).
  await memoSet("optimizacion", undo);
  if (areas.has("clean")) {
    onArea("clean");
    const rep = await clean(r.clean.map((c) => c.id)).catch(() => null);
    if (rep) {
      done.freed = rep.freed;
      done.files = rep.files;
    }
    await networkFix("dns").catch(() => false);
    await repairRun("optimize").catch(() => false);
  }
  return done;
}

export async function lastUndo(): Promise<Undo | null> {
  const u = await memoGet<Undo>("optimizacion");
  return u && (u.power || u.visuals || u.startup.length || u.services.length) ? u : null;
}

/** Puts back what the last optimization changed (the clean can't come back). */
export async function undo(): Promise<boolean> {
  const u = await lastUndo();
  if (!u) return false;
  let ok = true;
  if (u.power) await powerSet(u.power).catch(() => (ok = false));
  if (u.visuals) await visualsSet(u.visuals).catch(() => (ok = false));
  if (u.startup.length) {
    const now = await startupList().catch(() => []);
    for (const name of u.startup) {
      const it = now.find((s) => s.name === name);
      if (it && !it.enabled) await startupSet(it.id, true).catch(() => (ok = false));
    }
  }
  if (u.services.length) {
    const now = await servicesList().catch(() => []);
    for (const { name, was } of u.services) {
      const s = now.find((x) => x.name === name);
      if (s) await serviceSet(s, was).catch(() => (ok = false));
    }
  }
  if (ok) await memoSet("optimizacion", null);
  return ok;
}
