// @vitest-environment jsdom
// F6 out of a surface that takes every key (ui/lib/focusLeave.ts): the focus goes to the next
// element Tab would reach, past the inert, hidden fitting probes of Toolbar and Breadcrumb and past
// roving items (`tabindex="-1"`), so the keyboard is not left in the terminal.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { leaveFocus } from "../src/ui/lib/focusLeave";

beforeAll(() => {
  // jsdom lays nothing out: every element is drawn, unless it is under `visibility: hidden`.
  HTMLElement.prototype.checkVisibility = function (this: HTMLElement): boolean {
    return this.closest('[style*="visibility: hidden"]') === null;
  };
  HTMLElement.prototype.getClientRects = function (): DOMRectList {
    return [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList;
  };
});

afterEach(() => { document.body.innerHTML = ""; });

describe("F6 out of a terminal", () => {
  it("lands on the next tab stop, not on a probe or a roving item", () => {
    document.body.innerHTML = `
      <textarea id="term" tabindex="-1"></textarea>
      <div inert style="visibility: hidden"><button id="probe">More</button></div>
      <div role="toolbar"><button id="roving" tabindex="-1">Bold</button></div>
      <span style="visibility: hidden"><button id="hidden">Hidden</button></span>
      <button id="next">Next</button>`;
    const term = document.getElementById("term") as HTMLTextAreaElement;
    term.focus();
    leaveFocus(term, false);
    expect(document.activeElement?.id).toBe("next");
  });

  it("goes back to the previous tab stop with Shift", () => {
    document.body.innerHTML = `
      <button id="before">Before</button>
      <div inert><button id="probe">More</button></div>
      <textarea id="term"></textarea>`;
    const term = document.getElementById("term") as HTMLTextAreaElement;
    term.focus();
    leaveFocus(term, true);
    expect(document.activeElement?.id).toBe("before");
  });
});
