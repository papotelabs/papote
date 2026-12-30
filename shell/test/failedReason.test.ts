// @vitest-environment jsdom
// A plugin added here whose start failed: its store page says why in full (ui/settings/FailedReason.tsx),
// not only in a badge's tooltip, which a keyboard or a touch screen never shows.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { FailedReason, asSentence } from "../src/ui/settings/FailedReason";

afterEach(() => { document.body.innerHTML = ""; });

function draw(error: string | null): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  render(() => createComponent(FailedReason, { error }), host);
  return host;
}

describe("the failed plugin's reason as a sentence", () => {
  it("capitalises its first letter and adds a full stop when it has no end mark", () => {
    expect(asSentence("held back here")).toBe("Held back here.");
    expect(asSentence("  état inconnu ")).toBe("État inconnu.");
    expect(asSentence("ends with a path C:\\a\\notes")).toBe("Ends with a path C:\\a\\notes.");
  });

  it("keeps an end mark already there, even inside quotes or brackets", () => {
    expect(asSentence("Done.")).toBe("Done.");
    expect(asSentence("is it there?")).toBe("Is it there?");
    expect(asSentence("it stopped!")).toBe("It stopped!");
    expect(asSentence("it said \"no.\"")).toBe("It said \"no.\"");
    expect(asSentence("see the log (it failed.)")).toBe("See the log (it failed.)");
    expect(asSentence("and so on…")).toBe("And so on…");
  });

  it("leaves a reason starting with no letter as it is, and an empty one empty", () => {
    expect(asSentence("42 errors")).toBe("42 errors.");
    expect(asSentence("`x` missing")).toBe("`x` missing.");
    expect(asSentence("   ")).toBe("");
  });
});

describe("the failed plugin's reason on its page", () => {
  it("shows a long reason whole, as a sentence, on its own line across the header", () => {
    const why = String.raw`its permissions here were given to the copy in C:\a\notes, and this copy is in C:\b\notes: remove it from this workspace and add it again to give them to this one`;
    const shown = draw(why).querySelector("[data-part=failed-reason]");
    expect(shown?.textContent).toBe(`I${why.slice(1)}.`);
    expect(shown?.className).toContain("[overflow-wrap:anywhere]");
    expect(shown?.className).toContain("col-[1/-1]");
    expect(shown?.className).toContain("text-start");
    expect(shown?.className).not.toMatch(/truncate|line-clamp|nowrap|text-end|max-inline/);
  });

  it("draws nothing when there is no reason", () => {
    expect(draw(null).querySelector("[data-part=failed-reason]")).toBeNull();
    expect(draw("").querySelector("[data-part=failed-reason]")).toBeNull();
    expect(draw("  ").querySelector("[data-part=failed-reason]")).toBeNull();
  });
});
