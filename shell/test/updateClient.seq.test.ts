// The order of the update statuses (UpdateStatus.seq): the store keeps the highest seq seen and
// drops any answer or event whose seq is lower or equal, and any whose seq is not a whole number.

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { describe, expect, it } from "vitest";
import { READY, SETTINGS, available, downloading, ready, settle, startedWith, status, unstarted } from "./updateFakes";

/** The status as a payload with no `seq` key. */
function withoutSeq(s: UpdateStatus): Record<string, unknown> {
  const payload: Record<string, unknown> = { ...s };
  delete payload.seq;
  return payload;
}

describe("UpdatesController: the order of the statuses (seq)", () => {
  it("drops a status, answer or event, whose seq is lower than the one held", async () => {
    const { c, fake } = await startedWith(ready(10));
    fake.emit(available(9));
    expect(c.state.status).toEqual(ready(10));
    const run = c.check();
    fake.answer("update_check", status({ kind: "idle" }, 1));
    await run;
    expect(c.state.status).toEqual(ready(10));
    expect(c.state.command).toBeNull();
  });

  it("drops a status whose seq equals the one held, even when it says something else", async () => {
    const { c, fake } = await startedWith(ready(4));
    fake.emit(available(4));
    expect(c.state.status).toEqual(ready(4));
    const run = c.download();
    fake.answer("update_download", downloading(0, 4));
    await run;
    expect(c.state.status).toEqual(ready(4));
  });

  it("applies a status whose seq is higher, however far it jumps", async () => {
    const { c, fake } = await startedWith(ready(1));
    fake.emit(available(1_000_000));
    expect(c.state.status).toEqual(available(1_000_000));
  });

  it("drops a status whose seq is missing, NaN, Infinity, negative, fractional or a string", async () => {
    const { c, fake } = await startedWith(ready(1));
    const noSeq = withoutSeq(available(2));
    for (const seq of [undefined, null, Number.NaN, Number.POSITIVE_INFINITY, -1, 2.5, "2", [2]]) {
      fake.emit({ ...noSeq, seq });
      const run = c.check();
      fake.answer("update_check", { ...noSeq, seq });
      await run;
    }
    fake.emit(noSeq);
    expect(c.state.status).toEqual(ready(1));
  });

  it("refuses a seq past 2^53 (not a real case: a number there no longer counts one by one)", async () => {
    const { c, fake } = await startedWith(ready(Number.MAX_SAFE_INTEGER - 1));
    fake.emit(available(Number.MAX_SAFE_INTEGER));
    expect(c.state.status?.seq).toBe(Number.MAX_SAFE_INTEGER);
    fake.emit(available(2 ** 53));
    fake.emit(available(2 ** 53 + 2));
    expect(c.state.status?.seq).toBe(Number.MAX_SAFE_INTEGER);
  });

  it("does not store a first answer without a seq", async () => {
    const { c, fake } = unstarted();
    const done = c.start();
    await settle();
    const noSeq = withoutSeq(READY);
    fake.answer("update_status", noSeq);
    fake.answer("update_settings_get", SETTINGS);
    await done;
    expect(c.state.status).toBeNull();
    expect(c.state.loadError).toBe("Papote's update status could not be read.");
  });
});
