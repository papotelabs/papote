// `ui-graph`'s contract: its props and events as the shell reads them.

import { describe, expect, it } from "vitest";
import { COMPONENTS } from "../src/index.js";

describe("ui-graph contract", () => {
  it("takes the minimap, legend, focus and edge-label props", () => {
    expect(COMPONENTS["ui-graph"].props).toEqual(expect.arrayContaining(["minimap", "legend", "focus", "edgeLabels"]));
  });

  it("sends select, contextmenu and toggle", () => {
    expect(COMPONENTS["ui-graph"].events).toEqual(["select", "contextmenu", "toggle"]);
  });
});
