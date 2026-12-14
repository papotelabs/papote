// The wire maps Automated notes adds to (wiki: Automated notes › The host capability and the
// server's methods): the add card's line for `capability:automation`, word for word, and the
// Activity pane's label for the `automation` interface. The conflict reason is errorData.test.ts's,
// the general settings' two counts generalSettings.test.ts's.

import type { ActivityInterface } from "@bindings/ActivityInterface";
import type { HostCapability } from "@bindings/HostCapability";
import { describe, expect, it } from "vitest";
import { INTERFACE_LABEL } from "../src/state/activity";
import { HOST_WORDS, hostFlagsOf, hostIsLarge, isHostCapability } from "../src/state/hostLines";

describe("capability:automation on the add card", () => {
  it("says the wiki's line", () => {
    const capability: HostCapability = "automation";
    expect(HOST_WORDS[capability]).toBe("Has agents run on their own on your computer, on a schedule, with their tools, and pays for it from your providers");
  });

  it("is a capability this shell knows, flagged large as the core says", () => {
    expect(isHostCapability("automation")).toBe(true);
    const flags = hostFlagsOf([{ capability: "automation", large: true }, { capability: "automations", large: true }]);
    expect(flags).toEqual([{ capability: "automation", large: true }]);
    expect(hostIsLarge(flags, "automation")).toBe(true);
  });
});

describe("the automation interface in Activity", () => {
  it("has its label", () => {
    const iface: ActivityInterface = "automation";
    expect(INTERFACE_LABEL[iface]).toBe("Automation");
  });
});
