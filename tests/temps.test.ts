import { describe, expect, it } from "vitest";
import { heat, hottest } from "../src/core/temps";

describe("temps", () => {
  it("judges each part by its own measure", () => {
    expect(heat({ kind: "cpu", celsius: 60, max: null })).toBe("ok");
    expect(heat({ kind: "cpu", celsius: 78, max: null })).toBe("warm");
    expect(heat({ kind: "gpu", celsius: 90, max: null })).toBe("hot");
    expect(heat({ kind: "disk", celsius: 60, max: null })).toBe("warm");
    expect(heat({ kind: "disk", celsius: 60, max: 82 })).toBe("ok"); // an NVMe that says 82 °C is its limit
    expect(heat({ kind: "disk", celsius: 79, max: 82 })).toBe("hot");
  });
  it("keeps the hottest of each kind", () => {
    const h = hottest([
      { kind: "disk", name: "a", celsius: 40, max: null },
      { kind: "disk", name: "b", celsius: 48, max: null },
      { kind: "gpu", name: "g", celsius: 60, max: null },
    ]);
    expect(h.disk?.name).toBe("b");
    expect(h.cpu).toBeUndefined();
  });
});
