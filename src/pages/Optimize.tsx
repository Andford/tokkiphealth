// Optimizar: Tokkip looks at what slows the PC down, proposes it area by area
// (src/core/optimize.ts), you choose, he applies, and it all goes back with
// "Deshacer" (but the clean).

import { useEffect, useState } from "preact/hooks";
import { health } from "../core/api";
import { apply, lastUndo, proposals, review, undo, type Applied, type Area, type Review, type Undo } from "../core/optimize";
import { bytes } from "../core/format";
import { language, N_, t, tn } from "../i18n/i18n";
import { Icon } from "../ui/Icon";
import type { IconName } from "../ui/icons";
import { Tokkip } from "../ui/Tokkip";
import { AdminBanner } from "../ui/AdminBanner";
import { Sound } from "../core/sound";
import type { Power } from "../core/api";

type Step = "start" | "looking" | "review" | "applying" | "done";

export const PLAN_NAMES: Record<Power["name"], string> = {
  balanced: N_("Balanced"),
  high: N_("High performance"),
  saver: N_("Power saver"),
  custom: N_("A custom plan"),
};

const AREA_DOING: Record<Area, string> = {
  startup: N_("Turning off startup programs…"),
  power: N_("Changing the power plan…"),
  visuals: N_("Lightening the visual effects…"),
  services: N_("Turning off services this PC doesn't use…"),
  clean: N_("Cleaning and caring for the disk…"),
};

const planOf = (guid: string | null) =>
  guid === "381b4222-f694-41f0-9685-ff5bb260df2e" ? "balanced" : guid === "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" ? "high" : guid === "a1841308-3541-4fab-bc81-f71556f20b4a" ? "saver" : "custom";

export function Optimize() {
  const [step, setStep] = useState<Step>("start");
  const [r, setR] = useState<Review | null>(null);
  const [areas, setAreas] = useState<Set<Area>>(new Set());
  const [pickStartup, setPickStartup] = useState<Set<number>>(new Set());
  const [pickServices, setPickServices] = useState<Set<string>>(new Set());
  const [doing, setDoing] = useState<Area | null>(null);
  const [done, setDone] = useState<Applied | null>(null);
  const [last, setLast] = useState<Undo | null>(null);
  const [elevated, setElevated] = useState(true);
  const [undone, setUndone] = useState<boolean | null>(null);

  useEffect(() => {
    void lastUndo().then(setLast);
    void health().then((h) => setElevated(h.elevated));
  }, []);

  const look = async () => {
    setStep("looking");
    setUndone(null);
    const rv = await review();
    const n = proposals(rv);
    setR(rv);
    setAreas(new Set((Object.keys(n) as Area[]).filter((a) => n[a] > 0)));
    setPickStartup(new Set(rv.startup.map((s) => s.id)));
    setPickServices(new Set(rv.services.map((s) => s.name)));
    setStep("review");
    Sound.play("pop");
  };

  const go = async () => {
    if (!r) return;
    setStep("applying");
    const d = await apply(r, areas, { startup: pickStartup, services: pickServices }, setDoing);
    setDone(d);
    setDoing(null);
    setLast(await lastUndo());
    setStep("done");
    Sound.play("finish");
  };

  const putBack = async () => {
    const ok = await undo();
    setUndone(ok);
    setLast(await lastUndo());
    Sound.play(ok ? "pop" : "error");
  };

  const toggleArea = (a: Area) => {
    const n = new Set(areas);
    n.has(a) ? n.delete(a) : n.add(a);
    setAreas(n);
    Sound.play("tick");
  };

  const count = r ? proposals(r) : null;
  const changes = r && count ? [...areas].reduce((s, a) => s + (a === "startup" ? pickStartup.size : a === "services" ? pickServices.size : count[a]), 0) : 0;
  const state = step === "looking" ? "searching" : step === "applying" ? "working" : step === "done" ? "finished" : "idle";

  return (
    <>
      <section class="hero card compact">
        <Tokkip size={110} state={state} dancing={step === "done"} label="Tokkip" />
        <div class="hero-text">
          {step === "start" && (
            <>
              <h1 class="display">{t("Make your PC faster")}</h1>
              <p class="lead">{t("I'll look at what slows it down: what starts with Windows, the power plan, the effects, services and the disk. You choose, and everything but the clean can be undone.")}</p>
              <div class="actions">
                <button class="btn filled" onClick={look}>
                  <Icon name="rocket" size={20} />
                  {t("Review my PC")}
                </button>
              </div>
            </>
          )}
          {step === "looking" && (
            <>
              <h1 class="display">{t("Looking…")}</h1>
              <p class="lead">{t("What starts with Windows, the power plan, services and what can be cleaned.")}</p>
              <div class="bar busy" />
            </>
          )}
          {step === "review" && r && (
            <>
              <h1 class="display">{changes > 0 ? tn("{n} change to make", "{n} changes to make", changes) : t("Your PC is already in shape")}</h1>
              <p class="lead">{t("{cpu} · {ram} of memory", { cpu: r.info.cpu || t("This PC"), ram: bytes(r.info.ram) })}</p>
            </>
          )}
          {step === "applying" && (
            <>
              <h1 class="display">{t("Optimizing…")}</h1>
              <p class="lead">{doing ? t(AREA_DOING[doing]) : t("Getting ready…")}</p>
              <div class="bar busy" />
            </>
          )}
          {step === "done" && done && (
            <>
              <h1 class="display">{t("Your PC is lighter!")}</h1>
              <ul class="done-list">
                {done.startup > 0 && <li>{tn("{n} program no longer starts with Windows", "{n} programs no longer start with Windows", done.startup)}</li>}
                {done.power && <li>{t("New power plan")}</li>}
                {done.visuals && <li>{t("Lighter effects (after signing in again)")}</li>}
                {done.services > 0 && <li>{tn("{n} service turned off", "{n} services turned off", done.services)}</li>}
                {done.freed > 0 && <li>{t("{size} freed", { size: bytes(done.freed) })}</li>}
              </ul>
              <div class="actions">
                <button class="btn tonal" onClick={look}>
                  <Icon name="refresh" size={20} />
                  {t("Look again")}
                </button>
              </div>
            </>
          )}
        </div>
      </section>

      {done && done.needAdmin > 0 && !elevated && (
        <AdminBanner text={tn("{n} change needs administrator rights.", "{n} changes need administrator rights.", done.needAdmin)} />
      )}
      {step === "review" && !elevated && r && (r.services.length > 0 || r.startup.some((s) => s.admin)) && (
        <AdminBanner text={t("Services and some startup programs need administrator rights.")} />
      )}

      {last && step !== "applying" && (
        <div class="banner soft">
          <Icon name="undo" />
          <p>{t("Last optimization: {when}. You can put it back as it was.", { when: new Date(last.at).toLocaleDateString(language() === "es" ? "es-MX" : "en-US") })}</p>
          <button class="btn tonal" onClick={putBack}>
            {t("Undo")}
          </button>
        </div>
      )}
      {undone != null && (
        <div class="outcome" role="status">
          <Icon name={undone ? "check" : "warning"} />
          <p>{undone ? t("Everything is back as it was.") : t("Some things couldn't go back. Try as administrator.")}</p>
        </div>
      )}

      {step === "review" && r && count && (
        <>
          <section class="opt-grid">
            <AreaCard
              area="startup" icon="power" title={N_("Startup programs")} n={count.startup} on={areas.has("startup")} toggle={toggleArea}
              text={tn("{n} program slows Windows' start. They still open when you need them.", "{n} programs slow Windows' start. They still open when you need them.", count.startup)}
            >
              {r.startup.map((s) => (
                <label key={s.id} class="opt-item">
                  <input type="checkbox" class="check" checked={pickStartup.has(s.id)} onChange={() => setPickStartup(flip(pickStartup, s.id))} />
                  <span>{s.name}</span>
                </label>
              ))}
            </AreaCard>
            <AreaCard
              area="power" icon="bolt" title={N_("Power plan")} n={count.power} on={areas.has("power")} toggle={toggleArea}
              text={
                r.power.suggest
                  ? t("From {from} to {to}.", { from: t(PLAN_NAMES[r.power.name]), to: t(PLAN_NAMES[planOf(r.power.suggest)]) }) +
                    " " + (r.power.laptop ? t("A laptop stays balanced, for its battery.") : t("A desktop PC can give everything it has."))
                  : t("{plan}: the right one for this PC.", { plan: t(PLAN_NAMES[r.power.name]) })
              }
            />
            <AreaCard
              area="visuals" icon="sparkle" title={N_("Visual effects")} n={count.visuals} on={areas.has("visuals")} toggle={toggleArea}
              text={
                r.lighter
                  ? t("Turn off animations and transparency: with {ram} of memory, Windows feels lighter. It shows after signing in again.", { ram: bytes(r.info.ram) })
                  : t("This PC handles the effects fine.")
              }
            />
            <AreaCard
              area="services" icon="settings" title={N_("Windows services")} n={count.services} on={areas.has("services")} toggle={toggleArea}
              text={tn("{n} service this PC doesn't use. Only the ones that are safe here.", "{n} services this PC doesn't use. Only the ones that are safe here.", count.services)}
            >
              {r.services.map((s) => (
                <label key={s.name} class="opt-item">
                  <input type="checkbox" class="check" checked={pickServices.has(s.name)} onChange={() => setPickServices(flip(pickServices, s.name))} />
                  <span>
                    {s.display}
                    <small>{language() === "es" ? s.what : s.whatEn}</small>
                  </span>
                </label>
              ))}
            </AreaCard>
            <AreaCard
              area="clean" icon="sweep" title={N_("Clean and disk")} n={count.clean} on={areas.has("clean")} toggle={toggleArea}
              text={t("{size} of temporary files and caches, the disk's own optimization and the DNS cache. The Recycle Bin isn't touched.", {
                size: bytes(r.clean.reduce((s, c) => s + c.bytes, 0)),
              })}
            />
          </section>
          <div class="dock">
            <button class="btn text" onClick={look}>
              <Icon name="refresh" size={20} />
              {t("Look again")}
            </button>
            <p class="dock-count">{tn("{n} change to make", "{n} changes to make", changes)}</p>
            <button class="btn filled big" disabled={areas.size === 0 || changes === 0} onClick={go}>
              <Icon name="rocket" size={20} />
              {t("Optimize")}
            </button>
          </div>
        </>
      )}
    </>
  );
}

function flip<T>(s: Set<T>, x: T): Set<T> {
  const n = new Set(s);
  n.has(x) ? n.delete(x) : n.add(x);
  Sound.play("tick");
  return n;
}

function AreaCard(p: {
  area: Area; icon: IconName; title: string; text: string; n: number; on: boolean; toggle: (a: Area) => void; children?: preact.ComponentChildren;
}) {
  const fine = p.n === 0;
  return (
    <article class={`card opt-area ${fine ? "fine" : ""} ${p.on && !fine ? "on" : ""}`}>
      <header>
        <span class="stat-icon">
          <Icon name={fine ? "check" : p.icon} />
        </span>
        <h2>{t(p.title)}</h2>
        {fine ? (
          <span class="chip ok">{t("Already fine")}</span>
        ) : (
          <input type="checkbox" class="switch" checked={p.on} aria-label={t(p.title)} onChange={() => p.toggle(p.area)} />
        )}
      </header>
      <p class="opt-text">{p.text}</p>
      {!fine && p.on && p.children && <div class="opt-items">{p.children}</div>}
    </article>
  );
}
