// Mantenimiento a distancia, as the technician sees it (enroll this PC with
// the client's code) and as the client sees it in Preferencias (what's shared,
// and the switch to stop). What it sends is in src-tauri/src/tools/monitor.rs.

import { useEffect, useState } from "preact/hooks";
import { monitorEnroll, monitorGet, monitorLeave, monitorSend, pcInfo, type Monitor } from "../core/api";
import { language, t } from "../i18n/i18n";
import { Icon } from "./Icon";
import { Sound } from "../core/sound";

export const SHARED = (): string =>
  t("It sends how the PC is: health, free space, antivirus, temperatures, and its Windows and pending updates. Never your files, what you type or the pages you visit.");

function when(ms: number): string {
  if (!ms) return t("never");
  const min = Math.round((Date.now() - ms) / 60000);
  if (min < 2) return t("just now");
  if (min < 60) return t("{n} min ago", { n: min });
  return new Date(ms).toLocaleString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
}

const COLOUR: Record<string, string> = { green: "ok", yellow: "warn", red: "bad" };

function errorText(e: unknown): string {
  const s = String(e);
  if (s === "code") return t("A code has 8 letters and numbers, like ABCD-2345.");
  if (s.startsWith("404")) return t("No client has that code. Check it in the panel.");
  if (s.startsWith("net")) return t("I couldn't reach the panel. Is there internet?");
  if (s === "schtasks") return t("Windows didn't let me schedule the reports.");
  return t("Something went wrong ({why}).", { why: s.slice(0, 80) });
}

export function RemoteCard({ technician = false }: { technician?: boolean }) {
  const [m, setM] = useState<Monitor | null>(null);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [asking, setAsking] = useState(false);
  const [sent, setSent] = useState(false);

  useEffect(() => void monitorGet().then(setM), []);
  if (!m || (!technician && !m.on)) return null;

  const enroll = async () => {
    setBusy(true);
    setError("");
    try {
      const info = await pcInfo();
      setM(await monitorEnroll(code, info.name));
      Sound.play("proud");
    } catch (e) {
      setError(errorText(e));
      Sound.play("error");
    }
    setBusy(false);
  };
  const leave = async () => {
    setBusy(true);
    await monitorLeave().catch(() => {});
    setM(await monitorGet());
    setAsking(false);
    setBusy(false);
    Sound.play("tick");
  };
  const sendNow = async () => {
    setBusy(true);
    setError("");
    try {
      await monitorSend();
      setSent(true);
      Sound.play("pop");
    } catch (e) {
      setError(errorText(e));
    }
    setM(await monitorGet());
    setBusy(false);
  };

  return (
    <section class="card setting remote">
      <h2>
        <Icon name="remote" /> {t("Remote maintenance")}
        {m.on && <span class={`chip ${COLOUR[m.colour] ?? ""}`}>{t("Active")}</span>}
      </h2>
      {m.on ? (
        <>
          <p>
            {technician
              ? t("This PC reports to the panel every 30 minutes, as {client}.", { client: m.client || "—" })
              : t("Your technician (LoperStack) keeps an eye on this PC from afar, so they can help before something fails.")}
          </p>
          <p class="hint">{SHARED()}</p>
          <p class="hint">{t("Last report: {when}.", { when: when(m.lastOk) })}</p>
          {asking ? (
            <div class="remote-ask">
              <p>{technician ? t("The panel forgets this PC and it stops reporting.") : t("Your technician will no longer see how your PC is. You can ask them to turn it on again.")}</p>
              <div class="actions">
                <button class="btn text" onClick={() => setAsking(false)}>
                  {t("Cancel")}
                </button>
                <button class="btn tonal danger" disabled={busy} onClick={leave}>
                  {t("Stop sharing")}
                </button>
              </div>
            </div>
          ) : (
            <div class="actions">
              {technician && (
                <button class="btn tonal" disabled={busy} onClick={sendNow}>
                  <Icon name="send" size={20} />
                  {sent ? t("Sent") : t("Send a report now")}
                </button>
              )}
              <button class="btn text" onClick={() => setAsking(true)}>
                {technician ? t("Remove from the panel") : t("Stop sharing")}
              </button>
            </div>
          )}
        </>
      ) : (
        <>
          <p class="hint">{t("With the client's OK, this PC tells your panel how it is every 30 minutes, and you get an e-mail when something needs you.")}</p>
          <p class="hint">{SHARED()}</p>
          <div class="remote-enroll">
            <label class="field">
              <span>{t("Client's code (from the panel)")}</span>
              <input
                class="input mono"
                value={code}
                placeholder="ABCD-2345"
                maxLength={12}
                autoComplete="off"
                spellcheck={false}
                onInput={(e) => setCode((e.target as HTMLInputElement).value.toUpperCase())}
                onKeyDown={(e) => e.key === "Enter" && !busy && code && void enroll()}
              />
            </label>
            <button class="btn filled" disabled={busy || !code.trim()} onClick={enroll}>
              <Icon name={busy ? "refresh" : "remote"} size={20} />
              {busy ? t("Enrolling…") : t("Enroll this PC")}
            </button>
          </div>
        </>
      )}
      {error && (
        <p class="remote-error" role="alert">
          <Icon name="warning" size={18} /> {error}
        </p>
      )}
    </section>
  );
}
