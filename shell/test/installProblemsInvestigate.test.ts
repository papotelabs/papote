// @vitest-environment jsdom
// The install problems list (ui/settings/InstallSections.tsx) offers Investigate with every problem in words.

import type { InstallPlan } from "@bindings/InstallPlan";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { InstallProblems } from "../src/ui/settings/InstallSections";

afterEach(() => { document.body.innerHTML = ""; startConversation.mockClear(); });

describe("the install problems", () => {
  it("offers Investigate with each problem, the plugin and the version", async () => {
    const plan = {
      plugin: "git",
      version: "1.2.0",
      problems: [
        { kind: "incompatible", papote: "0.9.0", range: ">=1.0.0" },
        { kind: "unreadable-papote-range", range: "~~" },
      ],
    } as unknown as InstallPlan;
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => createComponent(InstallProblems, { plan }), host);
    host.querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
    await new Promise((r) => setTimeout(r, 0));
    dispose();
    const text = startConversation.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("It needs Papote >=1.0.0; this is Papote 0.9.0.");
    expect(text).toContain("cannot be read");
    expect(text).toContain("`git`");
    expect(text).toContain("- Version: 1.2.0");
    expect(text).toContain("- Problems: incompatible, unreadable-papote-range");
  });
});
