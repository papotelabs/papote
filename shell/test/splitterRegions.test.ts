// @vitest-environment jsdom
// `ui-splitter`'s regions (ui/lib/Splitter.tsx): the second one is built once, though the part reads
// it twice (whether there is one, then to draw it). Built twice, all it held existed twice, one copy
// off screen: an editor there had a twin on the same document, which lost an unsaved file's place
// when the person came back to it.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { SplitView } from "../src/ui/lib/Splitter";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const share = { value: 40, min: 10, max: 90 };

function host(): HTMLElement {
  const el = document.createElement("div");
  document.body.append(el);
  return el;
}

describe("a ui-splitter's second region", () => {
  it("is built once, and is the one on screen", () => {
    let built = 0;
    const at = host();
    dispose = render(() => createComponent(SplitView, {
      label: "Panes",
      share,
      first: "first",
      get second() {
        built++;
        const el = document.createElement("p");
        el.id = "second";
        return el;
      },
    }), at);
    expect(built).toBe(1);
    expect(at.querySelectorAll(".ui-splitter-region")).toHaveLength(2);
    expect(at.querySelector("#second")?.isConnected).toBe(true);
  });

  it("is not drawn when there is none", () => {
    const at = host();
    dispose = render(() => createComponent(SplitView, { label: "Panes", share, first: "first" }), at);
    expect(at.querySelectorAll(".ui-splitter-region")).toHaveLength(1);
  });
});
