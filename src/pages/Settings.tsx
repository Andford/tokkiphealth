// Preferencias: look (theme, colour), Tokkip, language, sounds, and about.

import { useEffect, useState } from "preact/hooks";
import { accentColor, autostartGet, autostartSet, monitorGet } from "../core/api";
import type { Page } from "../App";
import { loadTheme, saveTheme, SEEDS, type ThemeMode } from "../core/theme";
import { followsWindows, followWindows } from "../core/winaccent";
import { loadLook, saveLook, type Species } from "../tokkip/tokkip";
import { LANGUAGES, language, N_, setLanguage, t } from "../i18n/i18n";
import { Sound } from "../core/sound";
import { Icon } from "../ui/Icon";
import { OldVersion } from "../ui/OldVersion";
import { RemoteCard } from "../ui/Remote";
import { UpdateCard } from "../ui/Update";

const MODES: readonly { id: ThemeMode; label: string }[] = [
  { id: "system", label: N_("Like Windows") },
  { id: "light", label: N_("Light") },
  { id: "dark", label: N_("Dark") },
];

const SPECIES: readonly { id: Species; label: string }[] = [
  { id: "conejo", label: N_("Bunny") },
  { id: "gato", label: N_("Kitten") },
  { id: "perro", label: N_("Puppy") },
  { id: "robot", label: N_("Robot") },
  { id: "mapache", label: N_("Raccoon") },
];

declare const __APP_VERSION__: string;

export function Settings({ go }: { go: (p: Page) => void }) {
  const [autostart, setAutostart] = useState(false);
  useEffect(() => void autostartGet().then(setAutostart), []);
  const [theme, setTheme] = useState(loadTheme());
  const [windowsColour, setWindowsColour] = useState(followsWindows());
  const [accent, setAccent] = useState<string | null>(null);
  useEffect(() => void accentColor().then(setAccent), []);
  const [look, setLook] = useState(loadLook());
  const [sound, setSound] = useState(Sound.enabled);
  const [lang, setLang] = useState(language());
  const [remote, setRemote] = useState(false);
  useEffect(() => void monitorGet().then((m) => setRemote(m.on)), []);

  const pickTheme = (next: typeof theme) => {
    setTheme(next);
    saveTheme(next);
    Sound.play("tick");
  };

  return (
    <>
      <h1 class="display page-title">{t("Settings")}</h1>
      <OldVersion />

      <section class="card setting">
        <h2>
          <Icon name="palette" /> {t("Look")}
        </h2>
        <div class="segmented" role="radiogroup" aria-label={t("Theme")}>
          {MODES.map((m) => (
            <button key={m.id} role="radio" aria-checked={theme.mode === m.id} onClick={() => pickTheme({ ...theme, mode: m.id })}>
              {theme.mode === m.id && <Icon name="check" size={18} />}
              {t(m.label)}
            </button>
          ))}
        </div>
        <p class="hint">{t("Colour")}</p>
        <div class="swatches" role="radiogroup" aria-label={t("Colour")}>
          <button
            role="radio"
            aria-checked={windowsColour}
            aria-label={t("Windows' colour")}
            title={t("Windows' colour")}
            class="swatch windows"
            style={accent ? { background: accent } : undefined}
            onClick={async () => {
              setWindowsColour(true);
              await followWindows(true);
              setTheme(loadTheme());
              Sound.play("tick");
            }}
          >
            {windowsColour ? <Icon name="check" size={18} /> : <Icon name="windows" size={18} />}
          </button>
          {SEEDS.map((s) => (
            <button
              key={s || "tokkip"}
              role="radio"
              aria-checked={!windowsColour && theme.seed === s}
              aria-label={s ? s : t("Tokkip's colour")}
              class={`swatch ${s ? "" : "auto"}`}
              style={s ? { background: s } : undefined}
              onClick={() => {
                setWindowsColour(false);
                void followWindows(false);
                pickTheme({ ...theme, seed: s });
              }}
            >
              {!windowsColour && theme.seed === s && <Icon name="check" size={18} />}
            </button>
          ))}
        </div>
      </section>

      <section class="card setting">
        <h2>
          <Icon name="pets" /> Tokkip
        </h2>
        <div class="segmented" role="radiogroup" aria-label={t("Tokkip is a…")}>
          {SPECIES.map((s) => (
            <button
              key={s.id}
              role="radio"
              aria-checked={look.species === s.id}
              onClick={() => {
                const next = { ...look, species: s.id };
                setLook(next);
                saveLook(next);
                Sound.play("pop");
              }}
            >
              {look.species === s.id && <Icon name="check" size={18} />}
              {t(s.label)}
            </button>
          ))}
        </div>
        <label class="switch-row">
          <span>{t("Tokkip's sounds")}</span>
          <input
            type="checkbox"
            class="switch"
            checked={sound}
            onChange={(e) => {
              const on = (e.target as HTMLInputElement).checked;
              setSound(on);
              Sound.setEnabled(on);
              if (on) Sound.play("pop");
            }}
          />
        </label>
      </section>

      <section class="card setting">
        <h2>
          <Icon name="language" /> {t("Language")}
        </h2>
        <div class="segmented" role="radiogroup" aria-label={t("Language")}>
          {LANGUAGES.map((l) => (
            <button
              key={l.code}
              role="radio"
              aria-checked={lang === l.code}
              lang={l.code}
              onClick={() => {
                setLang(l.code);
                setLanguage(l.code);
              }}
            >
              {lang === l.code && <Icon name="check" size={18} />}
              {l.name}
            </button>
          ))}
        </div>
      </section>

      <section class="card setting">
        <h2>
          <Icon name="power" /> {t("When the PC starts")}
        </h2>
        <label class="switch-row">
          <span>{t("Open Tokkip when the PC starts")}</span>
          <input
            type="checkbox"
            class="switch"
            checked={autostart}
            onChange={async () => {
              const on = !autostart;
              setAutostart(on);
              await autostartSet(on).catch(() => setAutostart(!on));
              Sound.play("tick");
            }}
          />
        </label>
      </section>

      <UpdateCard />

      <RemoteCard />

      <section class="card setting">
        <h2>
          <Icon name="engineering" /> {t("Technician mode")}
        </h2>
        <p class="hint">{t("For whoever gives this PC its maintenance: step by step, with a report and the handover. Also with Ctrl+Shift+T.")}</p>
        <div class="actions">
          <button class="btn tonal" onClick={() => go("tech")}>
            <Icon name="engineering" size={20} />
            {t("Open the technician mode")}
          </button>
        </div>
      </section>

      <section class="card setting about">
        <h2>
          <Icon name="info" /> {t("About")}
        </h2>
        <p>
          <b>Tokkip Healthy PC</b> {__APP_VERSION__}
        </p>
        <p>
          {remote
            ? t("Made by Andy (LoperStack). No account and no telemetry: only the remote maintenance you agreed to leaves your PC.")
            : t("Made by Andy (LoperStack). Everything stays on your PC: no account, no cloud, no telemetry.")}
        </p>
        <p class="hint">{t("Maintenance")}: LoperStack</p>
        <p class="hint">{t("MIT License. Some tools follow Kudu (MIT, Advent Development). Icons: Material Symbols (Apache 2.0). YARA engine: boreal (MIT or Apache 2.0). Fonts: Roboto Flex and Fredoka (SIL OFL).")}</p>
      </section>
    </>
  );
}
