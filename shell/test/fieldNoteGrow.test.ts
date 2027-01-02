// @vitest-environment jsdom
// A field that grows keeps its width while a note shows under it (ui/lib/FieldNote.tsx `Noted`,
// RemoteTextField.tsx): with a note the wrapper is a column box, which took only its content's
// width in the row (QA: Files' search field at a third of its width under "Not a valid regular
// expression"). Without a note the wrapper takes no box.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { GROW, Noted } from "../src/ui/lib/FieldNote";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(grow: boolean) {
  const [error, setError] = createSignal<string | undefined>(undefined);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Noted, {
    id: "n", grow,
    get error() { return error(); },
    get children() { const input = document.createElement("input"); return input; },
  }), host);
  const wrapper = host.querySelector<HTMLElement>(".ui-field-noted");
  if (!wrapper) throw new Error("no wrapper");
  return { wrapper, setError };
}

const classes = (el: HTMLElement) => el.className.split(/\s+/);

describe("a field with a note under it", () => {
  it("takes the room left in its row while an error shows, when the field grows", () => {
    const { wrapper, setError } = mount(true);
    expect(classes(wrapper)).toContain("contents");
    setError("Not a valid regular expression");
    expect(classes(wrapper)).toEqual(expect.arrayContaining(["flex", "flex-col", "flex-1", "min-inline-0"]));
    setError(undefined);
    expect(classes(wrapper)).toContain("contents");
  });

  it("asks for room of its own in a row that wraps, with a note and without", () => {
    const { wrapper, setError } = mount(true);
    expect(GROW.split(" ")).toContain("[[data-wrap]>.contents>&]:basis-[14rem]");
    setError("Not a valid regular expression");
    expect(classes(wrapper)).toContain("[[data-wrap]>&]:basis-[14rem]");
  });

  it("keeps its content's width when the field does not grow", () => {
    const { wrapper, setError } = mount(false);
    setError("Required");
    expect(classes(wrapper)).toContain("flex-col");
    expect(classes(wrapper)).not.toContain("flex-1");
  });
});
