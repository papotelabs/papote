// The install plan's countdown: it runs from `expiresInMs` and the time the answer arrived, and
// never reads the server's `expiresAt` against the browser's clock.

import type { PluginInstallPlanResult } from "@bindings/PluginInstallPlanResult";
import { describe, expect, it } from "vitest";
import { expiryLeftMs } from "../src/state/installExpiry";

const plan = (expiresAt: number, expiresInMs: number) => ({ expiresAt, expiresInMs }) as Pick<PluginInstallPlanResult, "expiresAt" | "expiresInMs">;
const left = (p: Pick<PluginInstallPlanResult, "expiresAt" | "expiresInMs">, arrivedAt: number, now: number) => expiryLeftMs(p.expiresInMs, arrivedAt, now);

describe("expiryLeftMs", () => {
  it("counts down from when the answer arrived", () => {
    const p = plan(0, 600_000);
    expect(left(p, 1_000, 1_000)).toBe(600_000);
    expect(left(p, 1_000, 241_000)).toBe(360_000);
    expect(left(p, 1_000, 601_000)).toBe(0);
    expect(left(p, 1_000, 700_000)).toBeLessThan(0);
  });

  it("ignores a skewed `expiresAt`, whatever the two clocks say", () => {
    const honest = plan(601_000, 600_000);
    const behind = plan(-86_400_000, 600_000);
    const ahead = plan(Date.now() + 10 * 86_400_000, 600_000);
    for (const now of [1_000, 301_000, 601_000]) {
      expect(left(behind, 1_000, now)).toBe(left(honest, 1_000, now));
      expect(left(ahead, 1_000, now)).toBe(left(honest, 1_000, now));
    }
  });
});
