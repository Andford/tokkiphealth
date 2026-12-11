// How hot is hot, for each part, and what to do about it.

import type { Temp } from "./api";
import { N_ } from "../i18n/i18n";

export type Heat = "ok" | "warm" | "hot";

/** Processors and graphics cards run warm by design; disks shouldn't. A disk that says its own limit is judged by it. */
export function heat(t: Pick<Temp, "kind" | "celsius" | "max">): Heat {
  const c = t.celsius;
  switch (t.kind) {
    case "cpu":
      return c >= 85 ? "hot" : c >= 72 ? "warm" : "ok";
    case "gpu":
      return c >= 87 ? "hot" : c >= 77 ? "warm" : "ok";
    case "disk":
      if (t.max) return c >= t.max - 5 ? "hot" : c >= t.max - 15 ? "warm" : "ok";
      return c >= 65 ? "hot" : c >= 55 ? "warm" : "ok";
  }
}

export const HEAT_LABEL: Record<Heat, string> = { ok: N_("Normal"), warm: N_("Warm"), hot: N_("Hot") };

export const KIND_LABEL: Record<Temp["kind"], string> = { cpu: N_("Processor (approx.)"), gpu: N_("Graphics card"), disk: N_("Disk") };

/** In a sentence ("your processor is…"). */
export const PART_NAME: Record<Temp["kind"], string> = { cpu: N_("processor"), gpu: N_("graphics card"), disk: N_("disk") };

/** What to do when it's hot. */
export const ADVICE: Record<Temp["kind"], string> = {
  cpu: N_("Check that the vents aren't blocked and the fans aren't full of dust."),
  gpu: N_("Check that the vents aren't blocked and the fans aren't full of dust."),
  disk: N_("Give it some air. If it stays like this, it's worth having it checked."),
};

/** The hottest reading of each kind (one number for the report and Home). */
export function hottest(list: Temp[]): Partial<Record<Temp["kind"], Temp>> {
  const out: Partial<Record<Temp["kind"], Temp>> = {};
  for (const t of list) if (!out[t.kind] || t.celsius > out[t.kind]!.celsius) out[t.kind] = t;
  return out;
}
