// The `mockup:` links a person or an agent is given: the Source view's "link to it" text, the
// menu's context for the prepared prompts, and the prompt itself. Each must stay a Markdown link
// whatever the mockup's name holds (wiki: Mockups plugin › What the person sees).

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { markdownLink, mockupLink } from "../shared/format.ts";
import type { MockupSummary } from "../shared/types.ts";
import { menuContextOf } from "../views/model.ts";

/** The link destination of a Markdown inline link, as CommonMark reads one without `<…>`: no space, no control, parentheses balanced. */
function destinationOf(markdown: string): string | null {
  const m = /^\[(?:\\.|[^\]\\])*\]\(([^\s()]*)\)$/.exec(markdown);
  return m?.[1] ?? null;
}

const summary = (id: string): MockupSummary => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at < 0 ? "" : id.slice(0, at), kind: "ui", path: `.papote/mockups/${id}.ui.json`, bytes: 1 };
};

describe("a mockup's link", () => {
  it("percent-encodes each segment of a name with a space", () => {
    expect(mockupLink("auth/Sign in")).toBe("mockup:auth/Sign%20in");
    expect(markdownLink("Sign in", "auth/Sign in")).toBe("[Sign in](mockup:auth/Sign%20in)");
    expect(destinationOf(markdownLink("Sign in", "auth/Sign in"))).toBe("mockup:auth/Sign%20in");
  });

  it.each(["Plugin details (B)", "a)b", "50% off", "Résumé", "x#y?z", "[draft] Home", "back\\slash"])("stays one Markdown link for the name %j", (name) => {
    const id = `my folder/${name}`;
    const link = markdownLink(name, id);
    const destination = destinationOf(link);
    expect(destination).not.toBeNull();
    expect(decodeURIComponent((destination ?? "").slice("mockup:".length))).toBe(id);
  });

  it("is what the backend's encoder writes, so the palette and the tab agree", () => {
    expect(mockupLink("my settings/Plugin details (B)")).toBe("mockup:my%20settings/Plugin%20details%20%28B%29");
  });
});

describe("the prepared prompts", () => {
  const manifest = JSON.parse(readFileSync(new URL("../plugin.json", import.meta.url), "utf8")) as {
    offer: { mockup: { context: Record<string, string> } };
    contribute: { "shell.menu": { id: string; prepared: { prompt: string } }[] };
  };

  it("are given the mockup's link encoded, which the menu offers", () => {
    expect(manifest.offer.mockup.context.link).toBe("string");
    const context = menuContextOf(summary("auth/Sign in"));
    expect(context.link).toBe("mockup:auth/Sign%20in");
    expect(Object.keys(context).sort()).toEqual(Object.keys(manifest.offer.mockup.context).sort());
  });

  it("never ask for a link built from the raw id", () => {
    for (const entry of manifest.contribute["shell.menu"]) expect(entry.prepared.prompt).not.toContain("mockup:{id}");
    const wiki = manifest.contribute["shell.menu"].find((e) => e.id === "wiki-page");
    expect(wiki?.prepared.prompt).toContain("{link}");
  });
});
