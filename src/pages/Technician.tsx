// Modo técnico: the maintenance you give a client's PC, step by step, with
// the picture before and after, the report, and the handover (Tokkip welcomes
// the client the next time the PC starts). Opened from Preferencias or with
// Ctrl+Shift+T; the client doesn't see it in the side bar.

import { useEffect, useState } from "preact/hooks";
import { handover, health, memoSet, monitorDoc, monitorGet, monitorSend, pcInfo, pcShutdown, reportSave, windowsVersion } from "../core/api";
import {
  STEPS, loadSession, newSession, nextVisit, reportHtml, runStep, saveSession, snapshot, stamp,
  type Session, type StepId, type Status,
} from "../core/technician";
import { bytes } from "../core/format";
import { language, t } from "../i18n/i18n";
import { Icon } from "../ui/Icon";
import type { IconName } from "../ui/icons";
import { Tokkip } from "../ui/Tokkip";
import { AdminBanner } from "../ui/AdminBanner";
import { WindowsBanner } from "../ui/WindowsBanner";
import { RemoteCard } from "../ui/Remote";
import { Sound } from "../core/sound";

export interface WelcomeMemo {
  pending: boolean;
  client: string;
  /** When the maintenance was handed over, and the next one. */
  at: number;
  next: number;
  /** When the client finished the welcome. */
  done?: number;
}

const STATUS_ICON: Record<Status, IconName> = { waiting: "schedule", running: "refresh", done: "check", failed: "warning", skipped: "close" };

export function Technician({ leave }: { leave: () => void }) {
  const [s, setS] = useState<Session | null>(null);
  const [running, setRunning] = useState<StepId | null>(null);
  const [elevated, setElevated] = useState(true);
  const [report, setReport] = useState<string | null>(null);
  const [handing, setHanding] = useState(false);
  const [shutdown, setShutdown] = useState(true);
  const [handed, setHanded] = useState(false);
  const [inPanel, setInPanel] = useState(false);

  useEffect(() => {
    void loadSession().then((x) => setS(x ?? newSession()));
    void health().then((h) => setElevated(h.elevated));
  }, []);

  const update = (next: Session) => {
    setS(next);
    void saveSession(next);
  };

  if (!s) return null;
  const started = s.before != null;
  const finished = s.finished > 0;

  const toggle = (id: StepId) => {
    const chosen = s.chosen.includes(id) ? s.chosen.filter((x) => x !== id) : [...s.chosen, id];
    update({ ...s, chosen });
    Sound.play("tick");
  };

  const start = async () => {
    let cur: Session = { ...s, started: Date.now(), info: await pcInfo(), before: await snapshot(), results: {}, freed: 0, finished: 0, after: null };
    update(cur);
    Sound.play("open");
    for (const step of STEPS) {
      if (!cur.chosen.includes(step.id)) continue;
      setRunning(step.id);
      cur = { ...cur, results: { ...cur.results, [step.id]: { status: "running", detail: "" } } };
      setS(cur);
      let freed = 0;
      const r = await runStep(step.id, (n) => (freed += n));
      cur = { ...cur, freed: cur.freed + freed, results: { ...cur.results, [step.id]: r } };
      update(cur);
      Sound.play(r.status === "failed" ? "error" : "tick");
    }
    setRunning(null);
    cur = { ...cur, after: await snapshot(), windows: await windowsVersion().catch(() => null), finished: Date.now() };
    update(cur);
    Sound.play("finish");
    // An enrolled PC tells the panel how it was left.
    if ((await monitorGet()).on) void monitorSend().catch(() => {});
  };

  const saveReport = async () => {
    const html = reportHtml(s);
    const path = await reportSave(html, stamp(s.finished || Date.now()));
    setReport(path);
    Sound.play("pop");
    // …and it goes to the panel too, with the PC's history.
    if ((await monitorGet()).on) {
      const day = new Date(s.finished || Date.now()).toLocaleDateString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "long", year: "numeric" });
      await monitorDoc(t("Maintenance of {date}", { date: day }), html).then(() => setInPanel(true)).catch(() => {});
    }
  };

  const handOver = async () => {
    const memo: WelcomeMemo = { pending: true, client: s.client.trim(), at: s.finished || Date.now(), next: nextVisit(s.finished || Date.now()) };
    await memoSet("bienvenida", memo);
    await handover(true).catch(() => {});
    await saveSession(null);
    setHanded(true);
    Sound.play("proud");
    if (shutdown) window.setTimeout(() => void pcShutdown(), 1500);
  };

  const fresh = () => {
    update(newSession());
    setReport(null);
    setHanding(false);
  };

  const b = s.before;
  const a = s.after;
  const state = running ? "working" : finished ? "finished" : "idle";

  if (handed) {
    return (
      <section class="hero card compact">
        <Tokkip size={110} state="finished" dancing label="Tokkip" />
        <div class="hero-text">
          <h1 class="display">{t("Handed over!")}</h1>
          <p class="lead">
            {shutdown
              ? t("The PC shuts down in a moment. When it starts again, I'll welcome {client}.", { client: s.client.trim() || t("the client") })
              : t("The next time someone signs in, I'll welcome {client}.", { client: s.client.trim() || t("the client") })}
          </p>
          <div class="actions">
            <button class="btn tonal" onClick={leave}>
              {t("Close the technician mode")}
            </button>
          </div>
        </div>
      </section>
    );
  }

  return (
    <>
      <section class="hero card compact tech">
        <Tokkip size={110} state={state} label="Tokkip" />
        <div class="hero-text">
          <p class="eyebrow">{t("Technician mode")}</p>
          <h1 class="display">{finished ? t("Maintenance done") : running ? t("Giving it maintenance…") : t("Maintenance, step by step")}</h1>
          <p class="lead">
            {finished
              ? t("{size} freed. Make the report and hand the PC over.", { size: bytes(s.freed) })
              : t("I take a picture of the PC before and after, run what you choose, and write the report for the client.")}
          </p>
        </div>
        <button class="btn text tech-leave" onClick={leave} disabled={!!running}>
          <Icon name="close" size={20} />
          {t("Leave")}
        </button>
      </section>

      <WindowsBanner />
      {!elevated && !finished && <AdminBanner text={t("For the full maintenance (restore point, services, repairs) open me as administrator. Your session is kept.")} />}

      {!started && (
        <section class="card setting">
          <label class="field">
            <span>{t("Client's name (optional)")}</span>
            <input class="input" value={s.client} placeholder={t("Ana")} onInput={(e) => update({ ...s, client: (e.target as HTMLInputElement).value.slice(0, 40) })} />
          </label>
        </section>
      )}

      <section class="card list-card">
        <ul class="steps">
          {STEPS.map((x, i) => {
            const r = s.results[x.id];
            const on = s.chosen.includes(x.id);
            const status: Status = r?.status ?? (started && on ? "waiting" : "skipped");
            return (
              <li key={x.id} class={`step ${started ? status : on ? "on" : "off"}`} style={`--i:${i}`}>
                {started ? (
                  <span class={`step-mark ${status}`}>
                    <Icon name={STATUS_ICON[status]} size={18} />
                  </span>
                ) : (
                  <input type="checkbox" class="switch" checked={on} aria-label={t(x.title)} onChange={() => toggle(x.id)} />
                )}
                <span class="step-text">
                  <b>
                    {t(x.title)} {x.long && !started && <span class="chip">{t("Takes a while")}</span>}
                  </b>
                  <span>{r?.detail || t(x.about)}</span>
                </span>
              </li>
            );
          })}
        </ul>
        {!started && (
          <div class="actions pad">
            <button class="btn filled big" disabled={s.chosen.length === 0} onClick={start}>
              <Icon name="engineering" size={20} />
              {t("Start the maintenance")}
            </button>
          </div>
        )}
      </section>

      {finished && b && a && (
        <section class="grid">
          <Compare icon="heart" label={t("Health")} before={`${b.score}`} after={`${a.score}`} better={a.score >= b.score} />
          <Compare icon="storage" label={t("Free space")} before={bytes(b.diskFree)} after={bytes(a.diskFree)} better={a.diskFree >= b.diskFree} />
          <Compare icon="power" label={t("Start with Windows")} before={`${b.startupOn}`} after={`${a.startupOn}`} better={a.startupOn <= b.startupOn} />
        </section>
      )}

      {started && (
        <section class="card setting">
          <label class="field">
            <span>{t("Technician's notes (they go in the report)")}</span>
            <textarea
              class="input"
              rows={3}
              value={s.notes}
              placeholder={t("I cleaned the fan and changed the thermal paste…")}
              onInput={(e) => update({ ...s, notes: (e.target as HTMLTextAreaElement).value.slice(0, 2000) })}
            />
          </label>
        </section>
      )}

      {!running && !handing && <RemoteCard technician />}

      {finished && !handing && (
        <div class="dock">
          <button class="btn text" onClick={fresh}>
            {t("New maintenance")}
          </button>
          <button class="btn tonal" onClick={saveReport}>
            <Icon name="report" size={20} />
            {report ? t("Report saved") : t("Make the report")}
          </button>
          <button class="btn filled big" onClick={() => setHanding(true)}>
            <Icon name="handshake" size={20} />
            {t("Hand over")}
          </button>
        </div>
      )}
      {report && (
        <div class="outcome" role="status">
          <Icon name="check" />
          <p>
            {t("Saved in {path}. Print it or save it as PDF from the browser.", { path: report })}
            {inPanel && <> {t("It's in the panel too.")}</>}
          </p>
        </div>
      )}

      {handing && (
        <section class="card handover">
          <Icon name="handshake" size={40} />
          <h2>{t("Hand the PC over")}</h2>
          <p>
            {t("The next time the PC starts, I'll introduce myself to {client}: what I do, the weekly clean, and whether to open with Windows.", {
              client: s.client.trim() || t("the client"),
            })}
          </p>
          <p class="hint">
            {t("Next maintenance suggested: {date}.", {
              date: new Date(nextVisit(s.finished)).toLocaleDateString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "long" }),
            })}
          </p>
          <label class="switch-row">
            <span>{t("Shut the PC down now")}</span>
            <input type="checkbox" class="switch" checked={shutdown} onChange={() => setShutdown(!shutdown)} />
          </label>
          <div class="actions">
            <button class="btn text" onClick={() => setHanding(false)}>
              {t("Cancel")}
            </button>
            <button class="btn filled big" onClick={handOver}>
              <Icon name={shutdown ? "power" : "handshake"} size={20} />
              {shutdown ? t("Hand over and shut down") : t("Hand over")}
            </button>
          </div>
        </section>
      )}
    </>
  );
}

function Compare({ icon, label, before, after, better }: { icon: IconName; label: string; before: string; after: string; better: boolean }) {
  return (
    <article class="card stat">
      <span class="stat-icon">
        <Icon name={icon} />
      </span>
      <p class="stat-label">{label}</p>
      <p class="stat-value compare">
        <span class="was">{before}</span>
        <Icon name="chevronRight" size={20} />
        <span class={better ? "better" : ""}>{after}</span>
      </p>
    </article>
  );
}
