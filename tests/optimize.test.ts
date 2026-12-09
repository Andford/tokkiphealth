import { describe, expect, it } from "vitest";
import { autoClean, isHeavy } from "../src/core/optimize";
import { newSession, nextVisit, reportHtml, stamp } from "../src/core/technician";
import type { RuleScan } from "../src/core/api";

const item = (name: string, command = "", enabled = true) => ({ name, command, enabled });

describe("optimize", () => {
  it("turns off what slows the start, never security, sync, drivers or Tokkip", () => {
    expect(isHeavy(item("Discord", "C:\\Users\\a\\AppData\\Local\\Discord\\Update.exe --processStart Discord.exe"))).toBe(true);
    expect(isHeavy(item("Spotify"))).toBe(true);
    expect(isHeavy(item("MicrosoftEdgeAutoLaunch_123"))).toBe(true);
    expect(isHeavy(item("Steam", "", false))).toBe(false);
    expect(isHeavy(item("SecurityHealth", "%windir%\\system32\\SecurityHealthSystray.exe"))).toBe(false);
    expect(isHeavy(item("OneDrive"))).toBe(false);
    expect(isHeavy(item("RtkAudUService", "C:\\Windows\\System32\\RtkAudUService64.exe"))).toBe(false);
    expect(isHeavy(item("Tokkip"))).toBe(false);
    expect(isHeavy(item("Steam Discord bridge for Avast"))).toBe(false);
  });

  it("cleans everything found but the Recycle Bin", () => {
    const r = (id: string, bytes: number) => ({ id, bytes }) as RuleScan;
    expect(autoClean([r("user-temp", 10), r("recycle-bin", 99), r("edge", 0)]).map((x) => x.id)).toEqual(["user-temp"]);
  });
});

describe("technician", () => {
  it("writes a report that escapes what was typed", () => {
    const s = { ...newSession(), client: "Ana <b>", notes: "Limpié <script>", finished: Date.UTC(2026, 11, 9) };
    const html = reportHtml(s);
    expect(html).toContain("Ana &lt;b&gt;");
    expect(html).not.toContain("<script>");
    expect(html).toContain("LoperStack");
  });

  it("suggests the next visit three months later and stamps file names", () => {
    const at = new Date(2026, 11, 9, 15, 30).getTime();
    expect(new Date(nextVisit(at)).getMonth()).toBe(2);
    expect(stamp(at)).toBe("2026-12-09-1530");
  });
});
