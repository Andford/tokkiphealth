// A newer Healthy PC: a banner on Home (Tokkip tells you, with what it brings)
// and the Updates card in Settings. Both install the same way: download,
// check it arrived whole, install silently, and the app opens again.

import { useEffect, useState } from "preact/hooks";
import { appUpdateInstall, appVersion, type AppUpdate } from "../core/api";
import { checkNow, current, onUpdate, setUpdatesOn, skip, skipped, updatesOn } from "../core/updates";
import { language, t } from "../i18n/i18n";
import { Icon } from "./Icon";
import { Sound } from "../core/sound";

function useUpdate(): AppUpdate | null {
  const [u, setU] = useState(current());
  useEffect(() => onUpdate(setU), []);
  return u;
}

function errorText(e: unknown): string {
  const s = String(e);
  if (s.startsWith("net")) return t("I couldn't reach GitHub. Is there internet?");
  if (s === "broken") return t("The download arrived incomplete, so I didn't install it. Try again.");
  return t("Something went wrong ({why}).", { why: s.slice(0, 80) });
}

/** Download + install, with its progress. */
function Installer({ update }: { update: AppUpdate }) {
  const [p, setP] = useState<number | null>(null);
  const [error, setError] = useState("");
  const go = async () => {
    setError("");
    setP(0);
    Sound.play("tick");
    try {
      await appUpdateInstall(update, setP);
      setP(1);
    } catch (e) {
      setP(null);
      setError(errorText(e));
      Sound.play("error");
    }
  };
  if (p !== null) {
    const done = p >= 1;
    return (
      <div class="update-progress" role="status">
        <div class="update-bar"><span style={{ width: `${Math.round(p * 100)}%` }} /></div>
        <p class="hint">{done ? t("Installing… Healthy PC will close and open again by itself.") : t("Downloading {pct}%…", { pct: Math.round(p * 100) })}</p>
      </div>
    );
  }
  return (
    <>
      <button class="btn filled" onClick={go}>
        <Icon name="download" size={20} />
        {t("Update to {version}", { version: update.version })}
      </button>
      {error && <p class="update-error" role="alert"><Icon name="warning" size={18} /> {error}</p>}
    </>
  );
}

function Notes({ update }: { update: AppUpdate }) {
  if (!update.notes.length) return null;
  return (
    <ul class="update-notes">
      {update.notes.slice(0, 5).map((n) => <li key={n}>{n}</li>)}
    </ul>
  );
}

export function UpdateBanner() {
  const u = useUpdate();
  const [open, setOpen] = useState(false);
  if (!u || skipped(u)) return null;
  return (
    <section class="card update-banner">
      <Icon name="new_releases" />
      <div class="update-body">
        <h2>{t("There's a new Healthy PC: {version}", { version: u.version })}</h2>
        {open ? <Notes update={u} /> : <button class="link" onClick={() => setOpen(true)}>{t("See what's new")}</button>}
        <div class="actions">
          <Installer update={u} />
          <button class="btn text" onClick={() => skip(u)}>{t("Later")}</button>
        </div>
      </div>
    </section>
  );
}

export function UpdateCard() {
  const u = useUpdate();
  const [version, setVersion] = useState("");
  const [on, setOn] = useState(updatesOn());
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState("");
  useEffect(() => void appVersion().then(setVersion), []);
  const look = async () => {
    setBusy(true);
    setMsg("");
    try {
      const found = await checkNow();
      if (!found) setMsg(t("You have the newest version."));
    } catch (e) {
      setMsg(errorText(e));
    }
    setBusy(false);
  };
  return (
    <section class="card setting">
      <h2>
        <Icon name="system_update" /> {t("Updates")}
      </h2>
      <p class="hint">{t("You have version {version}.", { version })}</p>
      <label class="switch-row">
        <span>{t("Tell me when there's a new version")}</span>
        <input type="checkbox" class="switch" checked={on} onChange={(e) => { const v = (e.target as HTMLInputElement).checked; setOn(v); setUpdatesOn(v); }} />
      </label>
      {u ? (
        <div class="update-found">
          <p><b>{t("Version {version} is ready", { version: u.version })}</b> · {new Date(u.date).toLocaleDateString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "long" })}</p>
          <Notes update={u} />
          <div class="actions"><Installer update={u} /></div>
        </div>
      ) : (
        <div class="actions">
          <button class="btn tonal" disabled={busy} onClick={look}>
            <Icon name="refresh" size={20} />
            {busy ? t("Looking…") : t("Look for updates")}
          </button>
        </div>
      )}
      {msg && <p class="hint">{msg}</p>}
    </section>
  );
}
