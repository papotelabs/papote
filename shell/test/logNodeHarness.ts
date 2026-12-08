// A `ui-log` node drawn alone in jsdom, for the widget's tests: a fake view runtime that keeps the
// node's command target, the node's props in a store, and animation frames on timers.

import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { vi } from "vitest";
import { RemoteLog } from "../src/log/RemoteLog";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

type Target = (name: string, args: Record<string, unknown>) => boolean;

/** Stubs what jsdom lacks for the widget: ResizeObserver, and frames run on a timer. */
export function stubLogDom(): void {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("requestAnimationFrame", (fn: (t: number) => void) => setTimeout(() => { fn(performance.now()); }, 0));
  vi.stubGlobal("cancelAnimationFrame", (h: ReturnType<typeof setTimeout>) => { clearTimeout(h); });
}

/** Lets the frames scheduled so far, and those they schedule, run. */
export async function frames(): Promise<void> {
  for (let i = 0; i < 4; i += 1) await new Promise((r) => setTimeout(r, 0));
}

/** Mounts a `ui-log` node of `workspace` with `props`; `dispose` takes it away. */
export function mountLog(workspace: string, props: Record<string, unknown>) {
  const targets = new Map<string, Target>();
  const events: [string, unknown][] = [];
  const rt = {
    registerTarget(node: string, target: Target) {
      targets.set(node, target);
      return () => { if (targets.get(node) === target) targets.delete(node); };
    },
    event: (_node: string, name: string, payload: unknown) => { events.push([name, payload]); },
  };
  const ctx = { rt, headingOffset: 0, root: () => undefined, el: () => undefined, setEl: () => undefined, domId: "v1", workspace, plugin: "p", view: "tab:t" } as unknown as Ctx;
  const [node, setNode] = createStore({ id: "out", tag: "ui-log", props: { label: "Output", ...props }, children: [] as unknown[] });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => createComponent(RemoteLog, { node: node as unknown as Parameters<typeof RemoteLog>[0]["node"], ctx }), root);
  const command = (name: string, args: Record<string, unknown> = {}) => {
    const target = targets.get("out");
    if (!target) throw new Error("no widget registered");
    target(name, args);
  };
  const setProp = (key: string, value: unknown) => { setNode("props", { [key]: value }); };
  return { root, events, command, setProp, dispose };
}
