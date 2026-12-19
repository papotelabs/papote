// @vitest-environment jsdom
// `ui-date-field` and `ui-time-field` drawn (ui/lib/DateTimeField.tsx, through RemoteForms.tsx): the
// system's date or time input under its label, the value in and out as `YYYY-MM-DD` or `HH:MM`, a
// value that is neither shown as none, the bounds, the hint and the error, and `change` sent once a
// whole value is in (`""` when emptied), shown at once.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { DateTimeField, dateTimeValue } from "../src/ui/lib/DateTimeField";
import { FakeWorker } from "./fakes";

let worker = new FakeWorker();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
let host: HTMLElement;
beforeEach(() => { worker = new FakeWorker(); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

/** Until the view's records are drawn (the worker's messages go through promises). */
const drawn = (selector: string) => vi.waitFor(() => {
  const el = host.querySelector<HTMLInputElement>(selector);
  if (!el) throw new Error(`no ${selector}`);
  return el;
});

async function mount(nodes: { id: string; tag: string; props: Record<string, unknown> }[]): Promise<void> {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "calendar", pluginName: "Calendar", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await vi.waitFor(() => { expect(worker.posted.length).toBeGreaterThan(0); });
  worker.emit({ t: "mutations", records: nodes.map((n, index) => ({
    op: "insert", parent: "~", index, node: { id: n.id, kind: "element", tag: n.tag, props: n.props, events: ["change"], children: [] },
  })) });
}
const changes = () => worker.posted
  .filter((m): m is { t: string; node: string; name: string; payload: unknown } => (m as { t?: string }).t === "event")
  .map((m) => [m.node, m.name, m.payload]);
const commit = (el: HTMLInputElement, value: string) => {
  el.value = value;
  el.dispatchEvent(new Event("change", { bubbles: true }));
};

describe("a date field and a time field in a view", () => {
  it("draw the system's inputs under their labels, with the value, bounds and notes", async () => {
    await mount([
      { id: "d", tag: "ui-date-field", props: { label: "Day", value: "2026-12-19", min: "2026-01-01", max: "not a day", hint: "The event's day" } },
      { id: "t", tag: "ui-time-field", props: { label: "Starts", labelHidden: true, value: "14:30:00", error: "Before the end", disabled: true } },
    ]);
    const day = await drawn("[data-node=d]");
    const time = await drawn("[data-node=t]");
    expect(day.type).toBe("date");
    expect(day.value).toBe("2026-12-19");
    expect(day.min).toBe("2026-01-01");
    expect(day.getAttribute("max")).toBeNull();
    expect(host.querySelector(`label[for="${day.id}"]`)?.textContent).toBe("Day");
    expect(document.getElementById(day.getAttribute("aria-describedby") ?? "")?.textContent).toBe("The event's day");
    expect(time.type).toBe("time");
    expect(time.value).toBe("14:30");
    expect(time.step).toBe("60");
    expect(time.getAttribute("aria-label")).toBe("Starts");
    expect(time.disabled).toBe(true);
    expect(time.getAttribute("aria-invalid")).toBe("true");
    expect(host.querySelector(".ui-time-field [role=alert]")?.textContent).toBe("Before the end");
  });

  it("send change with a whole value, or empty, and show it at once", async () => {
    await mount([
      { id: "d", tag: "ui-date-field", props: { label: "Day", value: "2026-12-19" } },
      { id: "t", tag: "ui-time-field", props: { label: "Starts" } },
    ]);
    const day = await drawn("[data-node=d]");
    const time = await drawn("[data-node=t]");
    commit(day, "2026-12-24");
    commit(time, "09:05");
    commit(day, "2026-12-24");
    commit(day, "");
    expect(changes()).toEqual([
      ["d", "change", { value: "2026-12-24" }],
      ["t", "change", { value: "09:05" }],
      ["d", "change", { value: "" }],
    ]);
    expect(day.value).toBe("");
  });
});

describe("the field alone", () => {
  it("reads a date or a time as such, and anything else as none", () => {
    expect(dateTimeValue("date", "2026-02-28")).toBe("2026-02-28");
    expect(dateTimeValue("date", "2026-02-30")).toBe("");
    expect(dateTimeValue("time", "23:59")).toBe("23:59");
    expect(dateTimeValue("time", "07:15:30.5")).toBe("07:15");
    expect(dateTimeValue("time", "7:15")).toBe("");
    expect(dateTimeValue("time", 715)).toBe("");
  });

  it("draws its label as the accessible name only when hidden, and no note without one", () => {
    const box = document.createElement("div");
    document.body.append(box);
    const seen: string[] = [];
    dispose = render(() => createComponent(DateTimeField, { kind: "date", label: "Day", value: "", onChange: (v: string) => { seen.push(v); } }), box);
    const input = box.querySelector("input");
    expect(box.querySelector("label")?.textContent).toBe("Day");
    expect(input?.getAttribute("aria-label")).toBeNull();
    expect(input?.getAttribute("aria-describedby")).toBeNull();
    if (input) commit(input, "2027-01-02");
    expect(seen).toEqual(["2027-01-02"]);
  });
});
