// @vitest-environment jsdom
// The names a conversation's tool calls are read by (ui/dock/toolNames.tsx): its workspace's
// plugins by their display name, then a linked MCP server by its name, else the id's rule; and
// outside a conversation, the id's rule alone.

import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  plugins: { typescript: { name: "TypeScript" }, same: { name: "same" } },
  links: [{ id: "gh", name: "GitHub" }],
  slugs: [] as (string | null)[],
}));

vi.mock("../src/state/plugins", () => ({
  usePlugins: (slug: () => string | null) => () => {
    fakes.slugs.push(slug());
    return { status: "ready", data: { plugins: fakes.plugins } };
  },
}));
vi.mock("../src/state/client", () => ({
  useTopic: () => () => ({ status: "ready", data: { links: fakes.links } }),
}));

const { ToolNamesProvider, useToolWords } = await import("../src/ui/dock/toolNames");

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function Names(props: { tools: string[] }): JSX.Element {
  const words = useToolWords();
  return props.tools.map((t) => {
    const li = document.createElement("li");
    li.textContent = words(t);
    return li;
  });
}

function mount(view: () => JSX.Element): HTMLElement {
  const host = document.createElement("ul");
  document.body.append(host);
  dispose = render(view, host);
  return host;
}

const texts = (host: HTMLElement) => [...host.querySelectorAll("li")].map((li) => li.textContent);
const TOOLS = ["typescript.definition", "gh.create_issue", "same.x", "papote.ask", "demo.roll_dice"];

describe("the names of a conversation's tool calls", () => {
  it("reads the workspace's plugins, then the linked servers, then the id", () => {
    const [ws] = createSignal<string | null>("dev");
    const host = mount(() => createComponent(ToolNamesProvider, {
      get workspace() { return ws(); },
      get children() { return createComponent(Names, { tools: TOOLS }); },
    }));
    expect(texts(host)).toEqual(["TypeScript · definition", "GitHub · create issue", "Same · x", "Papote · ask", "Demo · roll dice"]);
    expect(fakes.slugs).toContain("dev");
  });

  it("keeps the id's rule outside a conversation", () => {
    const host = mount(() => createComponent(Names, { tools: TOOLS }));
    expect(texts(host)).toEqual(["Typescript · definition", "Gh · create issue", "Same · x", "Papote · ask", "Demo · roll dice"]);
  });
});
