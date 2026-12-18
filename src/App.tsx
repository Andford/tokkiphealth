// The window: the sections down the side, the page on the right.

import { useEffect, useState } from "preact/hooks";
import { Icon } from "./ui/Icon";
import type { IconName } from "./ui/icons";
import { N_, onLanguageChange, t } from "./i18n/i18n";
import { Home } from "./pages/Home";
import { Clean } from "./pages/Clean";
import { Settings } from "./pages/Settings";
import { Storage } from "./pages/storage/Storage";
import { Software } from "./pages/Software";
import { Performance } from "./pages/Performance";
import { Protection } from "./pages/Protection";
import { Care } from "./pages/Care";
import { Optimize } from "./pages/Optimize";
import { Technician, type WelcomeMemo } from "./pages/Technician";
import { Welcome } from "./ui/Welcome";
import { memoGet } from "./core/api";
import { Sound } from "./core/sound";
import { checkSometimes } from "./core/updates";

export type Page = "home" | "optimize" | "clean" | "storage" | "software" | "speed" | "protect" | "care" | "settings" | "tech";

const NAV: readonly { id: Page; icon: IconName; label: string; soon?: boolean }[] = [
  { id: "home", icon: "home", label: N_("Home") },
  { id: "optimize", icon: "rocket", label: N_("Optimize") },
  { id: "clean", icon: "clean", label: N_("Clean") },
  { id: "storage", icon: "storage", label: N_("Storage") },
  { id: "software", icon: "software", label: N_("Software") },
  { id: "speed", icon: "speed", label: N_("Performance") },
  { id: "protect", icon: "shield", label: N_("Protection") },
  { id: "care", icon: "build", label: N_("Maintenance") },
];

export function App() {
  const [page, setPage] = useState<Page>("home");
  const [, relabel] = useState(0);
  const [welcome, setWelcome] = useState<WelcomeMemo | null>(null);
  const [fresh, setFresh] = useState(0);
  useEffect(() => onLanguageChange(() => relabel((n) => n + 1)), []);
  // Its own updates: quietly, once a day, a few seconds after opening.
  useEffect(() => {
    const id = window.setTimeout(() => void checkSometimes(), 4000);
    return () => window.clearTimeout(id);
  }, []);
  useEffect(() => {
    void memoGet<WelcomeMemo>("bienvenida").then((m) => m?.pending && setWelcome(m));
    // The technician mode isn't in the side bar: Ctrl+Shift+T opens it.
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "t") {
        e.preventDefault();
        setPage("tech");
        Sound.play("open");
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const go = (p: Page) => {
    if (p !== page) Sound.play("blip");
    setPage(p);
  };

  const item = (n: { id: Page; icon: IconName; label: string; soon?: boolean }) => (
    <button class="nav-item" aria-current={page === n.id ? "page" : undefined} onClick={() => go(n.id)}>
      <span class="nav-icon">
        <Icon name={n.icon} />
      </span>
      <span class="nav-label">{t(n.label)}</span>
      {n.soon && <span class="nav-soon">{t("Soon")}</span>}
    </button>
  );

  return (
    <div class="shell">
      <nav class="rail" aria-label={t("Sections")}>
        <div class="brand">
          <span class="brand-mark">
            <Icon name="heart" size={20} />
          </span>
          <span class="brand-name">
            Healthy <b>PC</b>
          </span>
        </div>
        {NAV.map(item)}
        <span class="rail-gap" />
        {item({ id: "settings", icon: "settings", label: N_("Settings") })}
      </nav>
      <main class="page" key={`${page}-${fresh}`}>
        {page === "home" && <Home go={go} />}
        {page === "optimize" && <Optimize />}
        {page === "tech" && <Technician leave={() => go("home")} />}
        {page === "clean" && <Clean />}
        {page === "storage" && <Storage />}
        {page === "software" && <Software />}
        {page === "speed" && <Performance />}
        {page === "settings" && <Settings go={go} />}
        {page === "protect" && <Protection />}
        {page === "care" && <Care />}
      </main>
      {welcome && (
        <Welcome
          memo={welcome}
          onDone={() => {
            setWelcome(null);
            setPage("home");
            setFresh((n) => n + 1);
          }}
        />
      )}
    </div>
  );
}
