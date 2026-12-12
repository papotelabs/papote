import { describe, expect, it } from "vitest";
import { devServerOptions } from "../../scripts/dev-server-options.mjs";

describe("devServerOptions", () => {
  it("turns off HMR and the file watcher under the dev loop", () => {
    expect(devServerOptions({ PAPOTE_DEV_LOOP_REQUEST: "C:\repo\target\restart-request" })).toEqual({ hmr: false, watch: null });
  });

  it("leaves Vite's defaults otherwise", () => {
    expect(devServerOptions({})).toEqual({});
    expect(devServerOptions({ PAPOTE_DEV_LOOP_REQUEST: "" })).toEqual({});
  });
});
