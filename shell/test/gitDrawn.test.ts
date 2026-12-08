// @vitest-environment jsdom
// The Git family drawn from a view's props (ui/lib/git): a commit or blame time `Date` cannot hold
// (a plugin sending nanoseconds) is left out at the model, so the row is drawn without a time
// rather than the whole view throwing a RangeError while it draws.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Blame } from "../src/ui/lib/git/Blame";
import { CommitList } from "../src/ui/lib/git/CommitList";
import { blameRowsOf, commitsOf } from "../src/ui/lib/git/gitModel";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

/** Now in nanoseconds: far past the ±8.64e15 ms a `Date` holds. */
const NANOS = 1_765_000_000_000 * 1e6;

describe("a git time out of Date's range", () => {
  it("draws the commit without its time", () => {
    const commits = commitsOf([{ hash: "abcdef1234", subject: "Fix", at: NANOS }, { hash: "1234567abc", subject: "Start", at: 1_765_000_000_000 }]);
    const host = mount(() => createComponent(CommitList, { label: "History", commits }));
    expect(host.querySelectorAll("[role=option]")).toHaveLength(2);
    expect(host.querySelector('[data-hash="abcdef1234"] time')).toBeNull();
    expect(host.querySelector('[data-hash="1234567abc"] time')).not.toBeNull();
  });

  it("draws the blame run without its time", () => {
    const rows = blameRowsOf([{ from: 1, to: 2, hash: "abcdef1234", author: "Ann", at: -NANOS }]);
    const host = mount(() => createComponent(Blame, { label: "Blame", text: "a\nb\n", rows }));
    expect(host.querySelectorAll("[data-line]")).toHaveLength(2);
    expect(host.querySelector("time")).toBeNull();
    expect(host.querySelector("button")?.textContent).toContain("Ann");
  });
});
