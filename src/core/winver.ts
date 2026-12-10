// Until when each Windows gets security updates, so Tokkip can say when this
// one no longer does. From Microsoft's lifecycle pages (checked December
// 2026): Windows 11 Home and Pro get 24 months per version, Enterprise and
// Education 36; Windows 10 ended on 14 Oct 2025 and gets security only with
// ESU, which for homes runs until 12 Oct 2027. A version newer than this
// table is taken as supported.

import type { WinVersion } from "./api";
import { language, t } from "../i18n/i18n";

/** End of updates, as yyyy-mm-dd. */
const HOME: Record<string, string> = {
  "21H2": "2023-10-10",
  "22H2": "2024-10-08",
  "23H2": "2025-11-11",
  "24H2": "2026-10-13",
  "25H2": "2027-10-12",
  "26H2": "2029-10-09",
};
const BUSINESS: Record<string, string> = {
  "21H2": "2024-10-08",
  "22H2": "2025-10-14",
  "23H2": "2026-11-10",
  "24H2": "2027-10-12",
  "25H2": "2028-10-10",
};
const WIN10_END = "2025-10-14";
export const ESU_END = "2027-10-12";
/** The version to move to. */
export const LATEST = "26H2";

export type Support =
  /** Gets updates, and will for a while. */
  | { state: "ok"; until: string | null }
  /** Stops getting them within three months. */
  | { state: "soon"; until: string }
  /** No longer gets them. */
  | { state: "ended"; since: string }
  /** Windows 10: security only if it's enrolled in ESU. */
  | { state: "esu"; until: string };

const business = (edition: string) => /^(Enterprise|Education|IoTEnterprise|ServerRdsh)/i.test(edition) && !/S$/.test(edition);
const ltsc = (edition: string) => /S$|LTSC/i.test(edition) && /Enterprise/i.test(edition);
const SOON = 90 * 864e5;

export function support(v: Pick<WinVersion, "windows" | "version" | "edition" | "build">, now = Date.now()): Support | null {
  if (!v.build) return null;
  const at = (d: string) => new Date(`${d}T12:00:00`).getTime();
  if (ltsc(v.edition)) return { state: "ok", until: null };
  if (v.windows === 10) {
    if (now < at(WIN10_END)) return { state: "ok", until: WIN10_END };
    return now < at(ESU_END) ? { state: "esu", until: ESU_END } : { state: "ended", since: ESU_END };
  }
  // 26H1 (build 28000) is for new hardware only: supported, with no date to show.
  if (v.build >= 28000 && v.build < 29000) return { state: "ok", until: null };
  const end = (business(v.edition) ? BUSINESS : HOME)[v.version.toUpperCase()];
  if (!end) {
    // Older than 21H2 (or unreadable): ended. Newer than the table: fine.
    return /^2[01]H[12]$|^1\d{3}$/.test(v.version) ? { state: "ended", since: "" } : { state: "ok", until: null };
  }
  if (now >= at(end)) return { state: "ended", since: end };
  if (at(end) - now < SOON) return { state: "soon", until: end };
  return { state: "ok", until: end };
}

export const longDate = (d: string) =>
  new Date(`${d}T12:00:00`).toLocaleDateString(language() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "long", year: "numeric" });

/** What to say about this Windows' support, or null when there's nothing to say. */
export function supportText(v: WinVersion, s: Support | null): string | null {
  if (!s) return null;
  const name = `${v.name || `Windows ${v.windows}`} ${v.version}`.trim();
  switch (s.state) {
    case "ok":
      return null;
    case "soon":
      return t("Your {name} stops getting security updates on {date}. Move it to {latest} before then, from Windows Update.", { name, date: longDate(s.until), latest: LATEST });
    case "ended":
      return s.since
        ? t("Your {name} stopped getting security updates on {date}. Move it to {latest} from Windows Update.", { name, date: longDate(s.since), latest: LATEST })
        : t("Your {name} no longer gets security updates. Move it to Windows 11 {latest} from Windows Update.", { name, latest: LATEST });
    case "esu":
      return t("Windows 10 only gets security updates if it's enrolled in Extended Security Updates (ESU), until {date}. Check in Windows Update that it is, or move to Windows 11 if the PC can.", { date: longDate(s.until) });
  }
}
