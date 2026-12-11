// Tokkip's welcome for the client, after the technician hands the PC over
// (memo "bienvenida"): he introduces himself, says what he does, and asks
// two things: when to clean every week, and whether to open with Windows.

import { useEffect, useRef, useState } from "preact/hooks";
import { autostartSet, handover, memoSet, monitorGet, monitorLeave, routineSet } from "../core/api";
import { SHARED } from "./Remote";
import type { WelcomeMemo } from "../pages/Technician";
import { language, N_, t } from "../i18n/i18n";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import { Tokkip } from "./Tokkip";
import { Sound } from "../core/sound";
import type { TokkipMotion } from "../tokkip/motion";

const DAYS = [N_("Mon"), N_("Tue"), N_("Wed"), N_("Thu"), N_("Fri"), N_("Sat"), N_("Sun")];
const DAY_NAMES = [N_("Monday"), N_("Tuesday"), N_("Wednesday"), N_("Thursday"), N_("Friday"), N_("Saturday"), N_("Sunday")];
const HOURS: readonly { hour: number; label: string }[] = [
  { hour: 9, label: N_("Morning") },
  { hour: 13, label: N_("Midday") },
  { hour: 17, label: N_("Afternoon") },
  { hour: 20, label: N_("Night") },
];
const DOES: readonly { icon: IconName; title: string; text: string }[] = [
  { icon: "sweep", title: N_("I keep it clean"), text: N_("Every week I take out what your PC no longer needs, on my own.") },
  { icon: "rocket", title: N_("I keep it fast"), text: N_("I watch what slows it down, and tell you when something's off.") },
  { icon: "shield", title: N_("I look after it"), text: N_("I check the antivirus and Windows' health, and I tell you how it feels.") },
];

export function Welcome({ memo, onDone }: { memo: WelcomeMemo; onDone: (name: string) => void }) {
  const [step, setStep] = useState(0);
  const [dir, setDir] = useState<1 | -1>(1);
  const [name, setName] = useState(memo.client);
  const [weekly, setWeekly] = useState(true);
  const [day, setDay] = useState(5);
  const [hour, setHour] = useState(13);
  const [autostart, setAutostart] = useState(false);
  const engine = useRef<TokkipMotion | null>(null);
  // When the technician enrolled the PC, the client is told, and can say no.
  const [remote, setRemote] = useState(false);
  const [share, setShare] = useState(true);
  useEffect(() => void monitorGet().then((m) => setRemote(m.on)), []);
  const steps = ["hello", "does", ...(remote ? ["remote"] : []), "weekly", "start", "done"];
  const LAST = steps.length - 1;
  const id = steps[step];

  useEffect(() => {
    Sound.play("open");
  }, []);

  const go = (to: number) => {
    setDir(to > step ? 1 : -1);
    setStep(to);
    Sound.play(to > step ? "blip" : "tick");
    if (to === LAST) window.setTimeout(() => engine.current?.triggerEmote("love", 2.2), 300);
  };

  const finish = async () => {
    await routineSet({ on: weekly, day, hour }).catch(() => {});
    await autostartSet(autostart).catch(() => {});
    await handover(false).catch(() => {});
    if (remote && !share) await monitorLeave().catch(() => {});
    await memoSet("bienvenida", { ...memo, pending: false, client: name.trim(), done: Date.now() } satisfies WelcomeMemo);
    Sound.play("finish");
    onDone(name.trim());
  };

  const date = (ms: number) => new Date(ms).toLocaleDateString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "long" });
  const who = name.trim();

  return (
    <div class="welcome" role="dialog" aria-modal="true" aria-label={t("Welcome")}>
      <div class="welcome-card">
        <div class="welcome-tokkip">
          <Tokkip
            size={step === 0 ? 170 : 120}
            state={step === LAST ? "finished" : "idle"}
            dancing={step === LAST}
            label="Tokkip"
            onReady={(e) => {
              engine.current = e;
              window.setTimeout(() => e.greet(), 500);
            }}
          />
        </div>
        <div class={`welcome-body ${dir > 0 ? "fwd" : "back"}`} key={step}>
          {id === "hello" && (
            <>
              <h1 class="display">{who ? t("Hi, {name}! I'm Tokkip", { name: who }) : t("Hi! I'm Tokkip")}</h1>
              <p class="lead">{t("From today I look after your computer. Your PC just got its maintenance and it's ready.")}</p>
              <label class="field">
                <span>{t("What should I call you?")}</span>
                <input class="input" value={name} placeholder={t("Your name")} maxLength={40} onInput={(e) => setName((e.target as HTMLInputElement).value)} />
              </label>
            </>
          )}
          {id === "does" && (
            <>
              <h1 class="display">{t("This is what I do for you")}</h1>
              <ul class="does">
                {DOES.map((d, i) => (
                  <li key={d.title} style={`--i:${i}`}>
                    <span class="stat-icon">
                      <Icon name={d.icon} />
                    </span>
                    <span>
                      <b>{t(d.title)}</b>
                      <small>{t(d.text)}</small>
                    </span>
                  </li>
                ))}
              </ul>
            </>
          )}
          {id === "remote" && (
            <>
              <h1 class="display">{t("Your technician looks after it too")}</h1>
              <p class="lead">{t("LoperStack can see how your PC is from afar, so they can help you before something fails.")}</p>
              <p class="remote-shares">{SHARED()}</p>
              <label class="switch-row big">
                <span>
                  <b>{t("Share my PC's health with my technician")}</b>
                  <small>{t("You can change it later in Settings.")}</small>
                </span>
                <input type="checkbox" class="switch" checked={share} onChange={() => setShare(!share)} />
              </label>
            </>
          )}
          {id === "weekly" && (
            <>
              <h1 class="display">{t("Your weekly clean")}</h1>
              <p class="lead">{t("Pick a time when your PC is usually on. I clean on my own, without opening any window.")}</p>
              <label class="switch-row">
                <span>{t("Clean every week")}</span>
                <input type="checkbox" class="switch" checked={weekly} onChange={() => setWeekly(!weekly)} />
              </label>
              <div class={`welcome-pick ${weekly ? "" : "muted"}`}>
                <div class="segmented days" role="radiogroup" aria-label={t("Day")}>
                  {DAYS.map((d, i) => (
                    <button key={d} role="radio" aria-checked={day === i} disabled={!weekly} onClick={() => { setDay(i); Sound.play("tick"); }}>
                      {t(d)}
                    </button>
                  ))}
                </div>
                <div class="segmented" role="radiogroup" aria-label={t("Time")}>
                  {HOURS.map((h) => (
                    <button key={h.hour} role="radio" aria-checked={hour === h.hour} disabled={!weekly} onClick={() => { setHour(h.hour); Sound.play("tick"); }}>
                      {t(h.label)} <small>{h.hour}:00</small>
                    </button>
                  ))}
                </div>
              </div>
            </>
          )}
          {id === "start" && (
            <>
              <h1 class="display">{t("When you turn on your PC")}</h1>
              <p class="lead">{t("I can open when Windows starts, to tell you how your PC feels. Or you open me whenever you want, from Start.")}</p>
              <label class="switch-row big">
                <span>
                  <b>{t("Open Tokkip when the PC starts")}</b>
                  <small>{t("You can change it later in Settings.")}</small>
                </span>
                <input type="checkbox" class="switch" checked={autostart} onChange={() => setAutostart(!autostart)} />
              </label>
            </>
          )}
          {id === "done" && (
            <>
              <h1 class="display">{who ? t("All set, {name}!", { name: who }) : t("All set!")}</h1>
              <p class="lead">
                {weekly
                  ? t("I'll clean every {day} at {hour}:00.", { day: language() === "es" ? t(DAY_NAMES[day]).toLowerCase() : t(DAY_NAMES[day]), hour })
                  : t("Weekly cleans are off; you can turn them on in Maintenance.")}
              </p>
              <p class="hint">
                {t("Maintenance done on {date}. Next one suggested: {next}.", { date: date(memo.at), next: date(memo.next) })}
                <br />
                {t("Maintenance")}: LoperStack
              </p>
            </>
          )}
        </div>
        <footer class="welcome-foot">
          <div class="dots" aria-hidden="true">
            {Array.from({ length: LAST + 1 }, (_, i) => (
              <span key={i} class={i === step ? "on" : i < step ? "past" : ""} />
            ))}
          </div>
          {step > 0 && step < LAST && (
            <button class="btn text" onClick={() => go(step - 1)}>
              {t("Back")}
            </button>
          )}
          {step < LAST ? (
            <button class="btn filled big" onClick={() => go(step + 1)}>
              {step === 0 ? t("Nice to meet you") : t("Next")}
              <Icon name="chevronRight" size={20} />
            </button>
          ) : (
            <button class="btn filled big" onClick={finish}>
              <Icon name="heart" size={20} />
              {t("Let's go")}
            </button>
          )}
        </footer>
      </div>
    </div>
  );
}
