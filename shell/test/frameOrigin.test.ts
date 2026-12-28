// @vitest-environment jsdom
// `ui-frame`'s checks (plugins/frameOrigin.ts) and the element made from them (ui/plugins/
// frameElement.ts): only an `http(s)` origin granted by `permissions.embed`, exactly or with a `:*`
// port, never Papote's own pages; sandboxed unless the plugin is power; `allow` kept to `frames`.

import { describe, expect, it, vi } from "vitest";

// Where the server is (state/remoteServer.ts): this machine unless a test says otherwise.
const remote = vi.hoisted(() => ({ value: false }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => remote.value }));

import { FRAME_SANDBOX, POWER_FRAME_SANDBOX, originGranted, planFrame, type FrameGrant } from "../src/plugins/frameOrigin";
import { frameElement } from "../src/ui/plugins/frameElement";

const SHELL = "http://tauri.localhost";

const grant = (over: Partial<FrameGrant> = {}): FrameGrant => ({
  power: false,
  embed: ["https://grafana.example.com", "http://localhost:*"],
  frames: { "https://grafana.example.com": { allow: ["fullscreen", "clipboard-write"] } },
  ...over,
});

const plan = (src: unknown, over: Partial<FrameGrant> = {}, extra: Record<string, unknown> = {}) =>
  planFrame({ src, title: "Dashboard", ...extra }, grant(over), SHELL);

describe("a frame's origin", () => {
  it("is shown when granted exactly", () => {
    expect(plan("https://grafana.example.com/d/abc?x=1")).toMatchObject({ ok: true, origin: "https://grafana.example.com", src: "https://grafana.example.com/d/abc?x=1" });
    expect(plan("https://grafana.example.com:443/")).toMatchObject({ ok: true });
  });

  it("is shown on any port of a :* entry, and only of its scheme and host", () => {
    expect(plan("http://localhost:3000/")).toMatchObject({ ok: true });
    expect(plan("http://localhost/")).toMatchObject({ ok: true });
    expect(plan("https://localhost:3000/")).toMatchObject({ ok: false });
    expect(plan("http://localhost.evil.com:3000/")).toMatchObject({ ok: false });
  });

  it("is refused when not granted", () => {
    expect(plan("https://grafana.example.com.evil.com/")).toMatchObject({ ok: false, message: expect.stringContaining("not granted") as unknown });
    expect(plan("https://other.example.com/")).toMatchObject({ ok: false });
    expect(plan("https://grafana.example.com:8443/")).toMatchObject({ ok: false });
    expect(plan("https://grafana.example.com/", { embed: [] })).toMatchObject({ ok: false });
  });

  it("is refused for Papote's own pages, even granted", () => {
    expect(plan(`${SHELL}/settings`, { embed: [SHELL] })).toMatchObject({ ok: false, message: expect.stringContaining("own pages") as unknown });
    expect(plan("http://papote-frame.localhost/", { embed: ["http://papote-frame.localhost"] })).toMatchObject({ ok: false });
    expect(plan("papote-frame://localhost/", { embed: ["papote-frame://localhost"] })).toMatchObject({ ok: false });
    expect(plan("http://ipc.localhost/", { embed: ["http://ipc.localhost"] })).toMatchObject({ ok: false });
  });

  it("is refused for any scheme but http and https", () => {
    for (const src of ["javascript:alert(1)", "data:text/html,<b>x</b>", "blob:https://grafana.example.com/1", "file:///C:/x", "about:blank", "", "  ", 42, null, "not a url"]) {
      expect(plan(src, { embed: ["https://grafana.example.com", "javascript:*"] }), String(src)).toMatchObject({ ok: false });
    }
  });

  it("needs a title", () => {
    expect(planFrame({ src: "https://grafana.example.com/", title: " " }, grant(), SHELL)).toMatchObject({ ok: false });
  });

  it("reads no entry that is not an http(s) origin as a grant", () => {
    expect(originGranted("https://a.example", ["*", ":*", "https://*", "https://a.example/path"])).toBe(false);
  });
});

describe("a frame when the server is another machine", () => {
  // The plugin and its grant come from the server: what it names "localhost" is this computer here.
  const LOCAL = [
    "http://localhost:3000/", "http://127.0.0.1:8080/admin", "http://[::1]:9000/", "http://192.168.1.1/", "http://10.0.0.5:8123/",
    "http://172.16.4.2/", "http://169.254.169.254/latest/meta-data", "http://nas/", "http://printer.local/", "http://[::ffff:127.0.0.1]:3000/", "http://[fd00::2]/", "http://0.0.0.0:5000/",
  ];
  /** A grant of exactly the origin of `src`, as a hostile or careless manifest would carry. */
  const granted = (src: string): Partial<FrameGrant> => ({ embed: [new URL(src).origin] });

  it.each(LOCAL)("never shows %s, even granted, and says why", (src) => {
    const refused = planFrame({ src, title: "Dashboard" }, grant(granted(src)), SHELL, true);
    expect(refused).toMatchObject({ ok: false, message: expect.stringContaining("this computer or its network") as unknown });
    expect(frameElement(refused).tagName).toBe("P");
    // The server on this machine: the same frame is the person's own, shown as before.
    expect(planFrame({ src, title: "Dashboard" }, grant(granted(src)), SHELL, false)).toMatchObject({ ok: true });
  });

  it("still shows a granted public origin, and still refuses one that is not granted", () => {
    expect(planFrame({ src: "https://grafana.example.com/d/1", title: "Dashboard" }, grant(), SHELL, true)).toMatchObject({ ok: true, sandbox: FRAME_SANDBOX });
    expect(planFrame({ src: "https://other.example.com/", title: "Dashboard" }, grant(), SHELL, true)).toMatchObject({ ok: false, message: expect.stringContaining("not granted") as unknown });
  });

  it("asks where the server is when the caller does not say", () => {
    expect(plan("http://localhost:3000/")).toMatchObject({ ok: true });
    remote.value = true;
    try {
      expect(plan("http://localhost:3000/")).toMatchObject({ ok: false, message: expect.stringContaining("another machine") as unknown });
      expect(plan("https://grafana.example.com/")).toMatchObject({ ok: true });
    } finally {
      remote.value = false;
    }
  });
});

describe("a frame's attributes", () => {
  it("are sandboxed for a plugin that is not power, with allow kept to frames", () => {
    const p = plan("https://grafana.example.com/", {}, { allow: ["fullscreen", "camera", "fullscreen"] });
    expect(p).toMatchObject({ ok: true, sandbox: FRAME_SANDBOX, allow: "fullscreen" });
    const el = frameElement(p);
    expect(el.tagName).toBe("IFRAME");
    expect(el.getAttribute("sandbox")).toBe("allow-scripts allow-forms allow-popups allow-same-origin");
    expect(el.getAttribute("allow")).toBe("fullscreen");
    expect(el.getAttribute("referrerpolicy")).toBe("no-referrer");
    expect(el.getAttribute("loading")).toBe("lazy");
    expect(el.getAttribute("title")).toBe("Dashboard");
    expect(el.getAttribute("src")).toBe("https://grafana.example.com/");
  });

  it("give a power plugin a sandbox with popups, dialogs and downloads, never top navigation", () => {
    const power = plan("https://grafana.example.com/", { power: true }, { allow: ["clipboard-write"] });
    expect(power).toMatchObject({ ok: true, sandbox: POWER_FRAME_SANDBOX, allow: "clipboard-write" });
    const attribute = frameElement(power).getAttribute("sandbox") ?? "";
    expect(attribute).toContain("allow-scripts");
    expect(attribute).toContain("allow-modals");
    expect(attribute).not.toContain("allow-top-navigation");
    expect(FRAME_SANDBOX).not.toContain("allow-top-navigation");
    expect(plan("https://grafana.example.com/", { power: true }, { sandbox: true })).toMatchObject({ sandbox: FRAME_SANDBOX });
  });

  it("give a frame with no `frames` entry no allow, and keep its height in bounds", () => {
    const p = plan("http://localhost:5173/", {}, { allow: ["fullscreen"], height: 200 });
    expect(p).toMatchObject({ ok: true, allow: "", height: 80 });
    const el = frameElement(p);
    expect(el.hasAttribute("allow")).toBe(false);
    expect(el.style.blockSize).toBe("80rem");
    expect(plan("http://localhost:5173/", {}, { height: 1 })).toMatchObject({ height: 4 });
    expect(plan("http://localhost:5173/", {}, { height: "12" })).toMatchObject({ height: null });
  });

  it("are a refusal line, never an iframe, for a refused src", () => {
    const el = frameElement(plan("javascript:alert(1)"));
    expect(el.tagName).toBe("P");
    expect(el.getAttribute("role")).toBe("alert");
    expect(el.textContent).toContain("This frame was not shown.");
  });
});
