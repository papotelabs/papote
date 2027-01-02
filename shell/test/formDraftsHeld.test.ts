// @vitest-environment jsdom
// A form draft's field holding an address with a credential in it (ui/settings/formDrafts.ts): the
// rule that tells one, and a form whose field shows straight from its draft (ItemRowForm): the
// field keeps what is typed, storage holds none of it nor what was kept before, the other fields
// are still kept, and the value is held in memory across a remount until a reload.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { flushPending } from "../src/state/keptCells";
import { formDraft, keepableAddress, resetHeldFields, type FormPlace } from "../src/ui/settings/formDrafts";
import { ItemRowForm } from "../src/ui/settings/ItemRowForm";
import { resetKept } from "./keptReset";

/** A credential-looking text, made at run time. */
const marker = () => ["kept", "test", "marker", String(Math.random()).slice(2)].join("-");
/** Whether any value in storage holds `text`. */
const stored = (text: string) => Object.values(localStorage).some((v) => String(v).includes(text));

describe("keepableAddress", () => {
  it("refuses a URL with any user info, a query or a fragment, anywhere in the text", () => {
    const token = marker();
    for (const bad of [
      ["https://", token, "@host.example/owner/repo"].join(""),
      ["https://me:", token, "@host.example"].join(""),
      "ssh://git@host.example/repo",
      ["https://host.example/mcp?api_key=", token].join(""),
      "https://host.example/#frag",
      ["URL: https://", token, "@host.example and more"].join(""),
      ["see ", "x".repeat(5000), " then https://host.example/?q=1"].join(""),
    ]) expect(keepableAddress(bad)).toBe(false);
  });

  it("takes plain addresses, folder paths, git@host:repo and half-typed text", () => {
    for (const good of [
      "https://host.example/mcp",
      "https://host.example/mcp then ?what",
      "git@host.example:repo.git",
      "C:\\plugins\\#mine",
      "/home/me/a?b",
      "https://",
      "://@?#",
      "",
      "a".repeat(20_000),
      "a://".repeat(5000),
    ]) expect(keepableAddress(good)).toBe(true);
  });
});

describe("a form whose field shows straight from its draft", () => {
  let dispose: (() => void) | undefined;
  const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
  afterEach(() => { unmount(); resetKept(); });

  const place: FormPlace = { workspace: null, form: "levels/test/add" };
  const kinds = [{ value: "program", label: "Program" }, { value: "network", label: "Network" }];
  function mount(): HTMLInputElement {
    unmount();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ItemRowForm, {
      label: "Add a row", kinds, busy: false, taken: () => null, onAdd: () => Promise.resolve(true),
      "data-part": "add-row", "data-action": "add-row", place,
    }), host);
    const field = host.querySelector<HTMLInputElement>('[data-field="row-target"]');
    if (field === null) throw new Error("no target field");
    return field;
  }
  function type(field: HTMLInputElement, text: string): void {
    field.value = text;
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
  }

  it("keeps what is typed in the field and in memory, never in storage, and the kind still kept", () => {
    formDraft(() => place, { kind: "program", target: "" }).set("kind", "network");
    let field = mount();
    type(field, "https://api.example");
    flushPending();
    expect(stored("api.example")).toBe(true);
    let last = "";
    for (const parts of [["https://", "@api.example"], ["https://api.example/?key=", ""]]) {
      const m = marker();
      last = [parts[0], m, parts[1]].join("");
      type(field, last);
      expect(field.value === last).toBe(true);
      flushPending();
      expect(stored(m)).toBe(false);
      expect(stored("api.example")).toBe(false);
      expect(stored("network")).toBe(true);
    }
    field = mount();
    expect(field.value === last).toBe(true);
    resetHeldFields();
    field = mount();
    expect(field.value).toBe("");
    expect(formDraft(() => place, { kind: "program", target: "" }).get("kind")).toBe("network");
  });

  it("drops the value held in memory when cleared, and when the field is keepable again", () => {
    const draft = formDraft(() => place, { kind: "program", target: "" });
    draft.set("target", ["https://", marker(), "@api.example"].join(""));
    expect(draft.held()).toBe(true);
    draft.set("target", "https://api.example");
    resetHeldFields();
    expect(draft.get("target")).toBe("https://api.example");
    draft.set("target", "ftp://u@h.example");
    draft.clear();
    expect(draft.held()).toBe(false);
  });

  it("replaces what it holds in memory whole when one of two held fields becomes keepable", () => {
    const two = formDraft(() => ({ workspace: "dev", form: "two" }), { a: "", b: "" });
    two.set("a", ["https://", marker(), "@a.example"].join(""));
    two.set("b", ["https://", marker(), "@b.example"].join(""));
    two.set("a", "https://a.example");
    expect(two.get("a")).toBe("https://a.example");
    resetHeldFields();
    expect(two.get("a")).toBe("https://a.example");
    expect(two.get("b")).toBe("");
  });
});
