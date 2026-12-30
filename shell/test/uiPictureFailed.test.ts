// @vitest-environment jsdom
// A tree drawn as a picture (ui/lib/diagrams/UiPicture.tsx) whose parts' chunk does not load: the
// picture says it could not be drawn, in its place, and the document around it stays.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/ui/plugins/RemoteNodes", () => { throw new TypeError("Failed to fetch dynamically imported module"); });

const { UiPicture } = await import("../src/ui/lib/diagrams/UiPicture");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("a picture whose parts do not load", () => {
  it("says it could not be drawn, the document kept, and logs why", async () => {
    const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const host = document.createElement("div");
    const before = document.createElement("p");
    before.textContent = "The message's text";
    host.append(before);
    document.body.append(host);
    const node = { id: "n", kind: "element" as const, tag: "ui-text", props: {}, events: [], children: [{ id: "nt", kind: "text" as const, data: "x" }] };
    dispose = render(() => createComponent(UiPicture, { workspace: "w", plugin: "mockups", lang: "ui", width: 320, node, label: "Mockup" }), host);
    await vi.waitFor(() => { expect(host.querySelector('[role="alert"][data-diagram-failed="ui"]')).not.toBeNull(); });
    expect(host.querySelector('[role="alert"]')?.textContent).toMatch(/^This diagram could not be drawn: .+/);
    expect(host.querySelector("figure[data-ui-picture]")).not.toBeNull();
    expect(before.isConnected).toBe(true);
    expect(logged).toHaveBeenCalledWith("A picture could not be drawn:", expect.anything());
    logged.mockRestore();
  });
});
