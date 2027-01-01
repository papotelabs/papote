// @vitest-environment jsdom
// Settings › Agent defaults (ui/settings/AgentRow.tsx): a bad value its file had (AgentEntry's
// `ignoredValues`, a bad `icon` or `color`) is a warning on the agent's row, counted and listed
// with the other ignored things, its field named and the core's words for why.

import type { AgentEntry } from "@bindings/AgentEntry";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));

const { AgentRow } = await import("../src/ui/settings/AgentRow");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function row(agent: AgentEntry): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(AgentRow, {
    agent, defaults: undefined, pluginName: null, workspace: "dev", workspaceName: "Dev", inheritedApproval: "important-only", generalEffort: null, onSaved: () => undefined,
  }), host);
  return host;
}

describe("an agent row's ignored values", () => {
  it("counts them in the toggle and lists each with its field and why", () => {
    const host = row({
      name: "cook", description: "", origin: { kind: "workspace" }, path: ".papote/agents/cook.md", disallowedTools: [], ignored: [], unmappedTools: [],
      ignoredValues: [{ field: "color", message: "“mauve” is not a colour: fig, lagoon, sage, iris, honey or neutral." }, { message: "A value was ignored." }],
    });
    expect(host.querySelector('[data-action="agent-warnings"]')?.textContent).toContain("2 ignored");
    const items = [...host.querySelectorAll('[data-agent-ignored="value"]')];
    expect(items.map((li) => [li.getAttribute("data-field"), li.textContent])).toEqual([
      ["color", "color “mauve” is not a colour: fig, lagoon, sage, iris, honey or neutral."],
      [null, "A value was ignored."],
    ]);
  });

  it("shows no warning for a file with none", () => {
    const host = row({ name: "cook", description: "", origin: { kind: "workspace" }, disallowedTools: [], ignored: [], unmappedTools: [], icon: "rocket", color: "iris" });
    expect(host.querySelector('[data-action="agent-warnings"]')).toBeNull();
    expect(host.querySelector("[data-agent-warnings]")).toBeNull();
  });
});
