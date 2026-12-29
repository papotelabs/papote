// @vitest-environment jsdom
// `ui-chip`'s `maxWidth` and `minWidth` drawn (ui/lib/layout.tsx): written as the chip's inline
// size bounds, the narrowest never past the widest, the caret at the end edge; a chip with neither
// has no style.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Chip, type ChipProps } from "../src/ui/lib/layout";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function chip(props: ChipProps): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Chip, props), host);
  const el = host.querySelector<HTMLElement>(".ui-chip");
  if (!el) throw new Error("no chip drawn");
  return el;
}

describe("a chip's width bounds", () => {
  it("writes the narrowest and the widest", () => {
    const el = chip({ label: "Branch…", caret: true, minWidth: 12, maxWidth: 9.5, onPress: () => undefined });
    expect(el.getAttribute("style")).toBe("max-inline-size: 9.5rem; min-inline-size: 9.5rem;");
    expect(el.querySelector(".ui-chip-caret")?.className).toContain("ms-auto");
  });

  it("writes the narrowest alone", () => {
    expect(chip({ label: "main", minWidth: 8 }).getAttribute("style")).toBe("min-inline-size: 8rem;");
  });

  it("has no style with neither", () => {
    expect(chip({ label: "main" }).getAttribute("style")).toBeNull();
  });
});
