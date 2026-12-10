import { describe, expect, it } from "vitest";
import { support } from "../src/core/winver";

const now = new Date("2026-12-10T12:00:00").getTime();
const w = (windows: number, version: string, edition = "Core", build = 26200) => ({ windows, version, edition, build });

describe("winver", () => {
  it("knows which Windows 11 still gets updates", () => {
    expect(support(w(11, "24H2", "Core", 26100), now)).toEqual({ state: "ended", since: "2026-10-13" });
    expect(support(w(11, "24H2", "Professional", 26100), now)?.state).toBe("ended");
    expect(support(w(11, "24H2", "Enterprise", 26100), now)).toEqual({ state: "ok", until: "2027-10-12" });
    expect(support(w(11, "25H2"), now)).toEqual({ state: "ok", until: "2027-10-12" });
    expect(support(w(11, "26H2"), now)).toEqual({ state: "ok", until: "2029-10-09" });
    expect(support(w(11, "27H2"), now)).toEqual({ state: "ok", until: null });
    expect(support(w(11, "23H2", "Enterprise", 22631), now)?.state).toBe("ended");
  });

  it("warns three months before", () => {
    expect(support(w(11, "25H2"), new Date("2027-08-01T12:00:00").getTime())).toEqual({ state: "soon", until: "2027-10-12" });
  });

  it("Windows 10 needs ESU, and LTSC goes its own way", () => {
    expect(support(w(10, "22H2", "Core", 19045), now)).toEqual({ state: "esu", until: "2027-10-12" });
    expect(support(w(10, "22H2", "Core", 19045), new Date("2028-01-01").getTime())?.state).toBe("ended");
    expect(support(w(10, "21H2", "EnterpriseS", 19044), now)).toEqual({ state: "ok", until: null });
    expect(support(w(11, "26H1", "Core", 28000), now)).toEqual({ state: "ok", until: null });
    expect(support({ windows: 0, version: "", edition: "", build: 0 }, now)).toBeNull();
  });
});
