// @vitest-environment jsdom
// A plugin's secret setting draws its manifest description's inline Markdown, as SettingRow does:
// an https link and a code span are drawn, while a `javascript:` link and HTML stay plain words.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, expect, it, vi } from "vitest";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return {
    ...real,
    useTopic: () => () => ({
      status: "ready", error: null, errorCode: null,
      data: { status: { mode: "vault", locked: false, vaultAvailable: true, created: true }, set: {} },
    }),
  };
});

import { SecretSetting } from "../src/ui/settings/SecretSetting";

let dispose: (() => void) | undefined;
let host: HTMLElement | undefined;

afterEach(() => {
  dispose?.();
  host?.remove();
  request.mockReset();
});

it("draws a link and code from the description, never a javascript: link or HTML", () => {
  request.mockResolvedValue({ plugin: "keeper", secrets: [], set: [] });
  host = document.createElement("div");
  document.body.append(host);
  const description = "Make one at [GitHub](https://github.com/settings/tokens), named `keeper`. <b>bold</b> [bad](javascript:alert(1))";
  dispose = render(() => createComponent(SecretSetting, {
    workspace: "dev", plugin: "keeper", pluginName: "Keeper", setting: "githubToken", title: "GitHub token", description, workspaceName: "Dev",
  }), host);
  const hint = host.querySelector<HTMLElement>('[id$="-hint"]');
  const links = [...(hint?.querySelectorAll("a") ?? [])].map((a) => a.getAttribute("href"));
  expect(links).toContain("https://github.com/settings/tokens");
  expect(links.some((href) => href?.startsWith("javascript"))).toBe(false);
  expect(hint?.querySelector("code")?.textContent).toBe("keeper");
  expect(hint?.querySelector("b")).toBeNull();
  expect(hint?.textContent).toContain("<b>bold</b>");
  expect(hint?.textContent).not.toContain("`keeper`");
});
