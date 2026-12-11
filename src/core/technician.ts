// The technician mode: what you do when you give a PC its maintenance. A
// session takes a picture of the PC before, runs the steps you pick (each
// one an existing tool), takes the picture after, and writes the report for
// the client. The session is kept (memo "tecnico"), so opening the app again
// as administrator picks up where it was.

import {
  clean, defenderRun, defenderStatus, driversInstall, driversScan, health, memoGet, memoSet, registryFix, registryScan, repairRun,
  restorePointCreate, scan, startupList, temps, updateRun, updatesList, windowsUpdates, windowsUpdatesInstall,
  type PcInfo, type WinVersion,
} from "./api";
import { longDate, support, supportText } from "./winver";
import { hottest } from "./temps";
import { apply, autoClean, proposals, review, type Area } from "./optimize";
import { bytes } from "./format";
import { language, N_, t, tn } from "../i18n/i18n";

export type StepId = "restore" | "windows" | "clean" | "optimize" | "protect" | "updates" | "drivers" | "registry" | "repair";
export type Status = "waiting" | "running" | "done" | "failed" | "skipped";

export interface StepInfo {
  id: StepId;
  title: string;
  about: string;
  /** On unless you turn it off. */
  on: boolean;
  /** Minutes it may take, roughly. */
  long?: boolean;
}

export const STEPS: readonly StepInfo[] = [
  { id: "restore", title: N_("Restore point"), about: N_("A way back for Windows before touching anything."), on: true },
  { id: "windows", title: N_("Windows Update"), about: N_("Windows' own updates: security, and the speed improvements Microsoft ships every month."), on: true, long: true },
  { id: "clean", title: N_("Clean"), about: N_("Temporary files and caches (not the Recycle Bin)."), on: true },
  { id: "optimize", title: N_("Optimize"), about: N_("Startup programs, power plan, effects, services and the disk."), on: true },
  { id: "protect", title: N_("Antivirus"), about: N_("Updates Windows Defender and runs a quick scan."), on: true, long: true },
  { id: "updates", title: N_("Program updates"), about: N_("Updates every program winget can."), on: true, long: true },
  { id: "drivers", title: N_("Drivers"), about: N_("Installs the drivers Windows Update has for this PC."), on: false, long: true },
  { id: "registry", title: N_("Registry"), about: N_("Removes entries of programs that are gone (backed up first)."), on: true },
  { id: "repair", title: N_("Repair Windows"), about: N_("SFC checks Windows' own files. Can take a while."), on: false, long: true },
];

export interface Snapshot {
  at: number;
  score: number;
  diskFree: number;
  diskTotal: number;
  startupOn: number;
  protectedNow: boolean;
  /** The hottest reading of each part, when Windows gives it (°C). */
  heat?: { cpu?: number; gpu?: number; disk?: number };
}

export interface StepResult {
  status: Status;
  /** What happened, in a line for the report. */
  detail: string;
}

export interface Session {
  started: number;
  client: string;
  notes: string;
  info: PcInfo | null;
  /** Which Windows, read at the end (Windows Update may have moved it on). */
  windows?: WinVersion | null;
  before: Snapshot | null;
  after: Snapshot | null;
  chosen: StepId[];
  results: Partial<Record<StepId, StepResult>>;
  /** Freed by the clean and the optimization together. */
  freed: number;
  finished: number;
}

export function newSession(): Session {
  return {
    started: Date.now(), client: "", notes: "", info: null, before: null, after: null,
    chosen: STEPS.filter((s) => s.on).map((s) => s.id), results: {}, freed: 0, finished: 0,
  };
}

export const loadSession = () => memoGet<Session>("tecnico");
export const saveSession = (s: Session | null) => memoSet("tecnico", s);

export async function snapshot(): Promise<Snapshot> {
  const [h, startup, d, ts] = await Promise.all([
    health(), startupList().catch(() => []), defenderStatus().catch(() => null), temps().catch(() => null),
  ]);
  const top = hottest(ts?.list ?? []);
  return {
    at: Date.now(), score: h.score, diskFree: h.diskFree, diskTotal: h.diskTotal,
    startupOn: startup.filter((s) => s.enabled).length, protectedNow: !!d?.realtime,
    heat: { cpu: top.cpu?.celsius, gpu: top.gpu?.celsius, disk: top.disk?.celsius },
  };
}

const ok = (detail: string): StepResult => ({ status: "done", detail });
const failed = (detail: string): StepResult => ({ status: "failed", detail });
const isAdmin = (e: unknown) => String(e).includes("admin");

/** Runs one step; never throws. `freed` adds what it freed. */
export async function runStep(id: StepId, freed: (n: number) => void): Promise<StepResult> {
  try {
    switch (id) {
      case "restore":
        return (await restorePointCreate()) ? ok(t("Restore point created")) : failed(t("Windows didn't create it (it allows one a day)"));
      case "windows": {
        const list = await windowsUpdates();
        if (list.length === 0) return ok(t("Windows was up to date"));
        const d = await windowsUpdatesInstall(list.map((u) => u.id));
        const kbs = list.map((u) => u.kb).filter(Boolean).slice(0, 4).join(", ");
        return (d.failed > 0 && d.installed === 0 ? failed : ok)(
          tn("{n} Windows update installed", "{n} Windows updates installed", d.installed) +
            (kbs ? ` (${kbs})` : "") + (d.reboot ? " · " + t("needs a restart") : ""),
        );
      }
      case "clean": {
        const rep = await clean(autoClean(await scan()).map((r) => r.id));
        freed(rep.freed);
        return ok(t("{size} freed", { size: bytes(rep.freed) }));
      }
      case "optimize": {
        const r = await review();
        const n = proposals(r);
        const areas = new Set((Object.keys(n) as Area[]).filter((a) => n[a] > 0 && a !== "clean"));
        const d = await apply(r, areas, { startup: new Set(r.startup.map((s) => s.id)), services: new Set(r.services.map((s) => s.name)) });
        const parts = [
          d.startup > 0 ? tn("{n} startup program off", "{n} startup programs off", d.startup) : "",
          d.power ? t("power plan adjusted") : "",
          d.visuals ? t("lighter effects") : "",
          d.services > 0 ? tn("{n} service off", "{n} services off", d.services) : "",
        ].filter(Boolean);
        // The disk's own care, here too (the clean step already cleaned).
        await repairRun("optimize").catch(() => false);
        return ok(parts.length ? parts.join(" · ") : t("Already optimized"));
      }
      case "protect": {
        await defenderRun("update");
        const scanned = await defenderRun("scan");
        const d = await defenderStatus();
        if (!scanned) return failed(t("Windows Defender couldn't scan"));
        return d.threats.length
          ? failed(tn("{n} threat found: check Protection", "{n} threats found: check Protection", d.threats.length))
          : ok(t("Up to date and no threats"));
      }
      case "updates": {
        const list = await updatesList();
        if (list == null) return { status: "skipped", detail: t("This PC has no winget") };
        let n = 0;
        for (const u of list) if (await updateRun(u.id).catch(() => false)) n++;
        return list.length === 0 ? ok(t("Everything was up to date")) : ok(t("{n} of {total} programs updated", { n, total: list.length }));
      }
      case "drivers": {
        const list = await driversScan();
        if (list.length === 0) return ok(t("Drivers up to date"));
        const d = await driversInstall(list.map((x) => x.id), false);
        return ok(tn("{n} driver installed", "{n} drivers installed", d.installed) + (d.reboot ? " · " + t("needs a restart") : ""));
      }
      case "registry": {
        const list = await registryScan();
        if (list.length === 0) return ok(t("Nothing to fix"));
        const fixed = await registryFix(list.map((o) => o.id));
        return ok(tn("{n} entry removed and backed up.", "{n} entries removed and backed up.", fixed.length));
      }
      case "repair":
        return (await repairRun("sfc")) ? ok(t("Windows' files checked")) : failed(t("SFC didn't finish"));
    }
  } catch (e) {
    return failed(isAdmin(e) ? t("Needs administrator rights") : String(e).slice(0, 120));
  }
}

// ── The report ────────────────────────────────────────────────────────────

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

/** The day after `days`, for "next maintenance". */
export function nextVisit(from: number, months = 3): number {
  const d = new Date(from);
  d.setMonth(d.getMonth() + months);
  return d.getTime();
}

/** The report as a page of its own: open it, print it, or save it as PDF. */
export function reportHtml(s: Session): string {
  const es = language() === "es";
  const day = (ms: number) => new Date(ms).toLocaleDateString(es ? "es-MX" : "en-US", { day: "numeric", month: "long", year: "numeric" });
  const b = s.before;
  const a = s.after;
  const row = (label: string, before: string, after: string, better: boolean) =>
    `<tr><td>${esc(label)}</td><td>${esc(before)}</td><td class="${better ? "up" : ""}">${esc(after)}</td></tr>`;
  const metrics =
    b && a
      ? [
          row(t("Health"), `${b.score}/100`, `${a.score}/100`, a.score > b.score),
          row(t("Free space"), bytes(b.diskFree), bytes(a.diskFree), a.diskFree > b.diskFree),
          row(t("Programs that start with Windows"), String(b.startupOn), String(a.startupOn), a.startupOn < b.startupOn),
          row(t("Antivirus"), b.protectedNow ? t("On") : t("Off"), a.protectedNow ? t("On") : t("Off"), a.protectedNow && !b.protectedNow),
          ...(["cpu", "gpu", "disk"] as const)
            .filter((k) => b.heat?.[k] != null && a.heat?.[k] != null)
            .map((k) =>
              row(
                { cpu: t("Processor temperature"), gpu: t("Graphics card temperature"), disk: t("Disk temperature") }[k],
                `${Math.round(b.heat![k]!)} °C`, `${Math.round(a.heat![k]!)} °C`, a.heat![k]! < b.heat![k]! - 1,
              ),
            ),
        ].join("")
      : "";
  const steps = STEPS.filter((x) => s.results[x.id])
    .map((x) => {
      const r = s.results[x.id]!;
      const mark = r.status === "done" ? "✓" : r.status === "skipped" ? "–" : "!";
      return `<li class="${r.status}"><span class="mark">${mark}</span><div><b>${esc(t(x.title))}</b><span>${esc(r.detail)}</span></div></li>`;
    })
    .join("");
  const info = s.info;
  const win = s.windows;
  const sup = win ? support(win) : null;
  const supLine = win ? supportText(win, sup) : null;
  const winRow = win && win.build
    ? `<div><span>${esc(t("Version"))}</span>${esc(`${win.version} (${win.build}.${win.ubr})`)}</div><div><span>${esc(t("Security updates"))}</span>${
        esc(sup?.state === "ok" ? (sup.until ? t("Until {date}", { date: longDate(sup.until) }) : t("Yes")) : sup?.state === "esu" ? t("Only with ESU") : sup?.state === "soon" ? t("Until {date}", { date: longDate(sup.until) }) : t("No"))
      }</div>`
    : "";
  return `<!doctype html><html lang="${es ? "es" : "en"}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(t("Maintenance report"))} · ${esc(info?.name ?? "")}</title>
<style>
:root{--ink:#24161d;--soft:#7a5a68;--line:#eed8e0;--card:#fff7f9;--accent:#8a2f52;--ok:#1f7a4d;--warn:#b4541a}
*{box-sizing:border-box}body{margin:0;font:15px/1.55 "Segoe UI",system-ui,sans-serif;color:var(--ink);background:#fff}
.page{max-width:760px;margin:0 auto;padding:40px 32px}
header{display:flex;align-items:center;gap:16px;border-bottom:2px solid var(--line);padding-bottom:20px}
.logo{width:52px;height:52px;border-radius:16px;background:var(--accent);display:grid;place-items:center;color:#fff;font-size:26px}
h1{font-size:26px;margin:0}header p{margin:2px 0 0;color:var(--soft)}
h2{font-size:17px;margin:28px 0 10px;color:var(--accent)}
.grid{display:grid;grid-template-columns:repeat(2,1fr);gap:8px 24px;background:var(--card);border-radius:14px;padding:14px 18px}
.grid div span{display:block;color:var(--soft);font-size:12px;text-transform:uppercase;letter-spacing:.04em}
table{width:100%;border-collapse:collapse}td,th{padding:9px 10px;border-bottom:1px solid var(--line);text-align:left}
th{font-size:12px;color:var(--soft);text-transform:uppercase;letter-spacing:.04em}td.up{color:var(--ok);font-weight:600}
ul{list-style:none;margin:0;padding:0;display:grid;gap:8px}
li{display:flex;gap:12px;align-items:flex-start;background:var(--card);border-radius:12px;padding:10px 14px}
li div{display:grid}li div span{color:var(--soft)}
.mark{width:24px;height:24px;border-radius:50%;display:grid;place-items:center;color:#fff;background:var(--ok);flex:none;font-weight:700}
li.failed .mark{background:var(--warn)}li.skipped .mark{background:#aaa}
.notes{white-space:pre-wrap;background:var(--card);border-radius:12px;padding:12px 16px}
.alert{margin:12px 0 0;padding:12px 16px;border-radius:12px;background:#fdecdc;color:#7a3a10}
.next{margin-top:24px;padding:14px 18px;border:2px solid var(--line);border-radius:14px}
footer{margin-top:36px;color:var(--soft);font-size:12px;display:flex;justify-content:space-between}
@media print{.page{padding:0}li,.grid,.notes{break-inside:avoid}}
</style></head><body><div class="page">
<header><div class="logo">♥</div><div><h1>${esc(t("Maintenance report"))}</h1><p>${esc(day(s.finished || Date.now()))}${s.client ? " · " + esc(s.client) : ""}</p></div></header>
${info ? `<h2>${esc(t("The PC"))}</h2><div class="grid">
<div><span>${esc(t("Name"))}</span>${esc(info.name)}</div><div><span>${esc(t("Windows"))}</span>${esc(info.os)}</div>
<div><span>${esc(t("Processor"))}</span>${esc(info.cpu)}</div><div><span>${esc(t("Memory"))}</span>${esc(bytes(info.ram))}</div>${winRow}</div>` : ""}
${supLine ? `<p class="alert">${esc(supLine)}</p>` : ""}
${metrics ? `<h2>${esc(t("Before and after"))}</h2><table><tr><th></th><th>${esc(t("Before"))}</th><th>${esc(t("After"))}</th></tr>${metrics}</table>` : ""}
${steps ? `<h2>${esc(t("What was done"))}</h2><ul>${steps}</ul>` : ""}
${s.freed > 0 ? `<p>${esc(t("In total, {size} freed.", { size: bytes(s.freed) }))}</p>` : ""}
${s.notes.trim() ? `<h2>${esc(t("Technician's notes"))}</h2><div class="notes">${esc(s.notes.trim())}</div>` : ""}
<div class="next"><b>${esc(t("Next maintenance"))}:</b> ${esc(day(nextVisit(s.finished || Date.now())))}. ${esc(t("Tokkip keeps the PC clean every week in the meantime."))}</div>
<footer><span>Tokkip Healthy PC</span><span>${esc(t("Maintenance"))}: LoperStack</span></footer>
</div></body></html>`;
}

/** 2026-12-09-1530, for the file name. */
export function stamp(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}`;
}
