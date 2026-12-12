// `richText`: a translated sentence cut at its `{name}` placeholders into `el` children.

import { describe, expect, it } from "vitest";
import { richText } from "../src/view/richText";
import { createView } from "../src/view/view";
import * as view from "../src/view/index";
import { fakePort } from "./fakePort";

function nodes() {
  const v = createView(fakePort().port);
  return {
    v,
    code: v.el("ui-code", {}, ["claude auth login"]),
    link: v.el("ui-link", { href: "papote:settings/providers" }, ["Providers"]),
  };
}

describe("richText", () => {
  it("places each node where its placeholder stands, the text around it in order", () => {
    const { code, link } = nodes();
    expect(richText("Run {command} in a terminal, then press Detect in {providers}.", { command: code, providers: link }))
      .toEqual(["Run ", code, " in a terminal, then press Detect in ", link, "."]);
  });

  it("follows the translation's order, and drops empty text at the ends and between nodes", () => {
    const { code, link } = nodes();
    expect(richText("{providers}{command}", { command: code, providers: link })).toEqual([link, code]);
    expect(richText("", {})).toEqual([]);
    expect(richText("No placeholder.", {})).toEqual(["No placeholder."]);
  });

  it("joins string and number parts to the text around them, and never reads a value again", () => {
    const { link } = nodes();
    expect(richText("{n} files in {where}, see {providers}", { n: 3, where: "{providers}", providers: link }))
      .toEqual(["3 files in {providers}, see ", link]);
  });

  it("leaves a placeholder missing from the map as written", () => {
    const { link } = nodes();
    expect(richText("Set it in {providers} or {other}.", { providers: link })).toEqual(["Set it in ", link, " or {other}."]);
    expect(richText("{toString} {constructor}", {})).toEqual(["{toString} {constructor}"]);
  });

  it("calls a function part at each use, so a placeholder may appear twice", () => {
    const { v } = nodes();
    let made = 0;
    const out = richText("{link} and {link}", { link: () => v.el("ui-link", { href: "papote:files" }, [`#${++made}`]) });
    expect(made).toBe(2);
    expect(out).toHaveLength(3);
    expect(out[1]).not.toBe(out[2]);
  });

  it("refuses a node used twice: it has one place in the tree", () => {
    const { link } = nodes();
    expect(() => richText("{providers} and {providers}", { providers: link })).toThrow(/\{providers\} is used twice/);
  });

  it("gives children el accepts", () => {
    const { v, link } = nodes();
    const sentence = v.el("ui-text", {}, richText("Open {providers}.", { providers: link }));
    expect(sentence.children).toHaveLength(3);
    expect(sentence.children[1]).toBe(link);
  });

  it("is exported by @papote/plugin/view", () => {
    expect(view.richText).toBe(richText);
  });
});
