// @vitest-environment jsdom
// RichText (ui/settings/WithPart.tsx): a translated sentence with elements drawn at their
// placeholders, its other words filled afterwards, so a value holding `{link}` stays words.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { describe, expect, it } from "vitest";
import { RichText, pieces } from "../src/ui/settings/WithPart";

describe("a sentence with elements", () => {
  it("cuts only at the elements' placeholders", () => {
    expect(pieces("{links} require it; remove {names} first.", ["links"])).toEqual([
      { part: "links" },
      { text: " require it; remove {names} first." },
    ]);
  });

  it("draws the elements and fills the words after, live", () => {
    const host = document.createElement("div");
    const [name, setName] = createSignal("Evil {links}");
    const dispose = render(() => createComponent(RichText, {
      text: "{links} require it; remove {names} first.",
      get values() { return { names: name() }; },
      parts: { links: () => { const a = document.createElement("a"); a.textContent = "Demo"; return a; } },
    }), host);
    expect(host.querySelectorAll("a")).toHaveLength(1);
    expect(host.textContent).toBe("Demo require it; remove Evil {links} first.");
    setName("Other");
    expect(host.textContent).toBe("Demo require it; remove Other first.");
    dispose();
  });
});
