// The temperatures Windows gives, each with how hot that is for that part.
// Read every 10 seconds while it's on screen.

import { useEffect, useState } from "preact/hooks";
import { temps, type Temps } from "../core/api";
import { ADVICE, heat, HEAT_LABEL, KIND_LABEL, PART_NAME } from "../core/temps";
import { t } from "../i18n/i18n";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import { AdminBanner } from "./AdminBanner";

const ICON: Record<string, IconName> = { cpu: "chip", gpu: "gpu", disk: "storage" };

export function TempsCard() {
  const [ts, setTs] = useState<Temps | null>(null);
  useEffect(() => {
    let alive = true;
    let timer = 0;
    const tick = async () => {
      const x = await temps().catch(() => null);
      if (!alive) return;
      if (x) setTs(x);
      timer = window.setTimeout(tick, document.hidden ? 30000 : 10000);
    };
    void tick();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, []);
  if (!ts) return null;
  const hot = ts.list.filter((x) => heat(x) === "hot");
  return (
    <section class="card temps">
      <header class="list-head">
        <h2 class="section-title">
          <Icon name="thermo" /> {t("Temperatures")}
        </h2>
      </header>
      {ts.list.length > 0 ? (
        <div class="temp-list">
          {ts.list.map((x) => {
            const h = heat(x);
            const pct = Math.min(100, Math.max(4, ((x.celsius - 20) / ((x.max ?? (x.kind === "disk" ? 75 : 100)) - 20)) * 100));
            return (
              <article key={x.kind + x.name} class={`temp heat-${h}`}>
                <span class="stat-icon">
                  <Icon name={ICON[x.kind]} />
                </span>
                <div class="temp-text">
                  <p class="stat-label">{t(KIND_LABEL[x.kind])}</p>
                  <p class="temp-name">{x.kind === "cpu" ? t("Windows' thermal zone") : x.name}</p>
                  <div class="temp-bar">
                    <span style={`width:${pct}%`} />
                  </div>
                </div>
                <div class="temp-value">
                  <b>{Math.round(x.celsius)}°C</b>
                  <span class="chip">{t(HEAT_LABEL[h])}</span>
                </div>
              </article>
            );
          })}
        </div>
      ) : (
        <p class="hint pad">{t("Windows doesn't give any temperature on this PC without a special driver.")}</p>
      )}
      {hot.length > 0 && (
        <div class="outcome warn">
          <Icon name="warning" />
          <p>{t(ADVICE[hot[0].kind])}</p>
        </div>
      )}
      {!ts.list.some((x) => x.kind === "cpu") && ts.list.length > 0 && (
        <p class="hint pad">{t("The processor's temperature needs a special driver on this PC; Tokkip doesn't install drivers.")}</p>
      )}
      {ts.needsAdmin && <AdminBanner text={t("Disks only say their temperature to administrators.")} />}
    </section>
  );
}

/** On Home: only when something is hot. */
export function HeatBanner({ go }: { go: () => void }) {
  const [hot, setHot] = useState<{ kind: string; label: string; c: number } | null>(null);
  useEffect(() => {
    void temps()
      .then((x) => {
        const h = x.list.filter((t) => heat(t) === "hot").sort((a, b) => b.celsius - a.celsius)[0];
        setHot(h ? { kind: h.kind, label: t(PART_NAME[h.kind]), c: Math.round(h.celsius) } : null);
      })
      .catch(() => {});
  }, []);
  if (!hot) return null;
  return (
    <div class="banner">
      <Icon name="thermo" />
      <p>
        {t("Your {part} is at {c}°C: that's hot.", { part: hot.label, c: hot.c })} {t(ADVICE[hot.kind as keyof typeof ADVICE])}
      </p>
      <button class="btn tonal" onClick={go}>
        {t("See temperatures")}
      </button>
    </div>
  );
}
