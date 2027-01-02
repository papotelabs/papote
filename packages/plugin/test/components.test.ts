import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps, type Tag } from "../src/components";
import { MAX_MARKDOWN_TEXT, type MarkdownLinkPayload, type MarkdownScroll } from "../src/markdown";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

describe("the component list", () => {
  it("lists, as data, the props and events the types give each tag", () => {
    type Listed<T extends Tag> = (typeof COMPONENTS)[T]["props"][number];
    type Events<T extends Tag> = (typeof COMPONENTS)[T]["events"][number];
    expectTypeOf<{ [T in Tag]: Listed<T> }>().toEqualTypeOf<{ [T in Tag]: keyof ComponentProps[T] }>();
    expectTypeOf<{ [T in Tag]: Events<T> }>().toEqualTypeOf<{ [T in Tag]: keyof ComponentEvents[T] }>();
    expect(Object.keys(COMPONENTS)).toHaveLength(103);
  });

  it("has ui-browser: page, label and quality in; live and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-browser"]).toEqual({ props: ["page", "label", "quality", "takeOver"], events: ["live", "held", "error"], children: false });
    expectTypeOf<ComponentProps["ui-browser"]["page"]>().toEqualTypeOf<"person" | { tab: number } | { conversation: string } | undefined>();
    expectTypeOf<ComponentEvents["ui-browser"]["live"]>().toEqualTypeOf<{ live: boolean }>();
  });

  it("has ui-capture: open, source and handle in; done, cancel and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-capture"]).toEqual({ props: ["open", "source", "handle"], events: ["done", "cancel", "error"], children: false });
    expectTypeOf<ComponentProps["ui-capture"]["source"]>().toEqualTypeOf<"auto" | "window" | undefined>();
    expectTypeOf<ComponentEvents["ui-capture"]["error"]["code"]>().toEqualTypeOf<"no-permission" | "no-gesture" | "capture-failed" | "clipboard-failed">();
    const v = createView(fakePort().port);
    const capture = v.el("ui-capture", { open: true, source: "window" }, [], {
      done: (p) => { expectTypeOf(p).toEqualTypeOf<{ copied: true }>(); },
      cancel: (p) => { expectTypeOf(p).toEqualTypeOf<{ reason: "escape" | "button" }>(); },
    });
    expect(capture.props).toEqual({ open: true, source: "window" });
  });

  it("has the file selector: a path field and the dialog alone, neither naming whose folders", () => {
    expect(COMPONENTS["ui-path-field"]).toMatchObject({ events: ["change"], children: false });
    expect(COMPONENTS["ui-file-dialog"]).toMatchObject({ events: ["change", "close"], children: false });
    for (const tag of ["ui-path-field", "ui-file-dialog"] as const) {
      expect(COMPONENTS[tag].props).toEqual(expect.arrayContaining(["mode", "value", "extensions", "writable", "start"]));
      // The scope is the view's own plugin, filled in by the shell: no prop may name one.
      expect(COMPONENTS[tag].props).not.toContain("plugin");
      expect(COMPONENTS[tag].props).not.toContain("workspace");
    }
    const v = createView(fakePort().port);
    const field = v.el("ui-path-field", { label: "Cache folder", mode: "folder" }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ path: string }>(); },
    });
    const dialog = v.el("ui-file-dialog", { title: "Move to", mode: "folder", open: true, writable: true }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ path: string }>(); },
    });
    expect([field.tag, dialog.tag]).toEqual(["ui-path-field", "ui-file-dialog"]);
  });

  it("has the Markdown document: text, the path its links resolve against, wikiLinks, httpLinks, scrollTo, and the link and scroll events", () => {
    expect(COMPONENTS["ui-markdown"]).toEqual({ props: ["text", "path", "wikiLinks", "httpLinks", "scrollTo"], events: ["link", "scroll"], children: false });
    expect(MAX_MARKDOWN_TEXT).toBe(524_288);
    const v = createView(fakePort().port);
    const doc = v.el("ui-markdown", { text: "# Read me\n\nSee [setup](docs/setup.md).", path: "README.md" }, [], {
      link: (p) => { expectTypeOf(p).toEqualTypeOf<MarkdownLinkPayload>(); },
      scroll: (p) => { expectTypeOf(p).toEqualTypeOf<MarkdownScroll>(); },
    });
    expect(doc.tag).toBe("ui-markdown");
    const back = v.el("ui-markdown", { text: "# Read me", scrollTo: { block: 3, top: 12, seq: 1 } });
    expect(back.tag).toBe("ui-markdown");
  });

  it("has the radio group, list box, rail and splitter, with their parent rules", () => {
    expect(COMPONENTS["ui-radio-group"]).toMatchObject({ events: ["change"], children: false });
    expect(COMPONENTS["ui-listbox"]).toMatchObject({ events: ["change", "toggle"], children: false });
    expect(COMPONENTS["ui-rail"]).toMatchObject({ events: ["select"], only: ["ui-rail-item", "ui-divider"] });
    expect(COMPONENTS["ui-rail-item"]).toMatchObject({ children: false, within: ["ui-rail"] });
    expect(COMPONENTS["ui-splitter"]).toMatchObject({ events: ["change", "narrow"], children: true });
    expect(COMPONENTS["ui-splitter"].props).toContain("narrow");
    expect(COMPONENTS["ui-chip"].props).toEqual(expect.arrayContaining(["caret", "size"]));
    expect(COMPONENTS["ui-checkbox"].props).toEqual(expect.arrayContaining(["detail", "badge"]));
  });

  it("has a row that justifies its items: start, between or end", () => {
    expect(COMPONENTS["ui-row"].props).toContain("justify");
    expectTypeOf<ComponentProps["ui-row"]["justify"]>().toEqualTypeOf<"start" | "between" | "end" | undefined>();
    const v = createView(fakePort().port);
    const row = v.el("ui-row", { justify: "between", wrap: true }, [v.el("ui-text", {}, ["README.md"]), v.el("ui-button", {}, ["Save"])]);
    expect(row.props).toMatchObject({ justify: "between", wrap: true });
  });

  it("has a row that grows in its row, as a growing text field does", () => {
    expect(COMPONENTS["ui-row"].props).toContain("grow");
    expectTypeOf<ComponentProps["ui-row"]["grow"]>().toEqualTypeOf<boolean | undefined>();
    const v = createView(fakePort().port);
    const group = v.el("ui-row", { gap: 1, grow: true }, [v.el("ui-text-field", { label: "Address", grow: true }), v.el("ui-icon-button", { icon: "ellipsis-vertical", label: "More actions" })]);
    expect(group.props).toMatchObject({ grow: true });
  });

  it("has an inset on a stack and a row: pad, padInline, padBlock on the gap scale", () => {
    for (const tag of ["ui-stack", "ui-row"] as const) expect(COMPONENTS[tag].props).toEqual(expect.arrayContaining(["pad", "padInline", "padBlock"]));
    expectTypeOf<ComponentProps["ui-row"]["pad"]>().toEqualTypeOf<0 | 1 | 2 | 3 | 4 | 5 | 6 | undefined>();
    expectTypeOf<ComponentProps["ui-stack"]["padInline"]>().toEqualTypeOf<ComponentProps["ui-stack"]["gap"]>();
    const v = createView(fakePort().port);
    const head = v.el("ui-row", { justify: "between", padInline: 3, padBlock: 2 }, [v.el("ui-text", {}, ["README.md"])]);
    expect(head.props).toMatchObject({ padInline: 3, padBlock: 2 });
    expect(v.el("ui-stack", { pad: 4 }).props).toMatchObject({ pad: 4 });
  });

  it("types a view's nodes of the new components", () => {
    const v = createView(fakePort().port);
    const pick = v.el("ui-listbox", { label: "Workspace", options: [{ value: "dev", label: "dev", icon: "folder", detail: "with its plugins" }] }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ value: string }>(); },
    });
    const rail = v.el("ui-rail", { label: "Panes", side: "end" }, [v.el("ui-rail-item", { key: "files", label: "Files", icon: "folder", pressed: true })], {
      select: (p) => { expectTypeOf(p).toEqualTypeOf<{ key: string }>(); },
    });
    const split = v.el("ui-splitter", { label: "Resize", value: 30 }, [], { change: (p) => { expectTypeOf(p).toEqualTypeOf<{ value: number }>(); } });
    expect([pick.tag, rail.tag, split.tag]).toEqual(["ui-listbox", "ui-rail", "ui-splitter"]);
    expect(rail.events).toEqual(["select"]);
  });

  it("lets a splitter's regions take turns when narrow, and tells the view when it crosses 40rem", () => {
    expectTypeOf<ComponentProps["ui-splitter"]["narrow"]>().toEqualTypeOf<"first" | "second" | undefined>();
    const v = createView(fakePort().port);
    const split = v.el("ui-splitter", { label: "Resize", narrow: "second" }, [v.el("ui-stack"), v.el("ui-stack")], {
      narrow: (p) => { expectTypeOf(p).toEqualTypeOf<{ narrow: boolean }>(); },
    });
    expect(split.props).toMatchObject({ narrow: "second" });
    expect(split.events).toEqual(["narrow"]);
  });
});
