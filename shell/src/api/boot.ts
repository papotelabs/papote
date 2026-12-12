// Where the boot screen reads Papote's start-up status, behind one seam so the screen does not
// care which it is:
//
// - In the Tauri app: the `boot_status`, `boot_retry` and `boot_open_logs` commands and the
//   `boot-status` event (crates/papote-app). Events sent before the listener exists are lost, so
//   `watch` listens first, then asks for the status once.
// - Under `pnpm dev`: scripts/papote-dev.mjs serves the same `BootStatus` at `/__papote/boot`,
//   polled; its two actions are POSTs with the header `X-Papote-Dev: 1`.
// - Anywhere else (a built shell in a plain browser), none: the shell starts as it would, and its
//   connection banner says there is no backend.

import type { BootStatus } from "@bindings/BootStatus";
import { isTauri } from "../state/external";

export interface BootTransport {
  /** Delivers every status it gets, starting with the current one; resolves to a stop function. */
  watch(onStatus: (status: BootStatus) => void, onUnavailable: () => void): Promise<() => void>;
  /** Starts again after a failure; answers the status once the new start is under way. */
  retry(): Promise<BootStatus>;
  /** Opens the log file with the system's default program; rejects with a sentence. */
  openLogs(): Promise<void>;
}

/** The transport for where the shell runs, or null when nothing reports a start-up. */
export function bootTransport(): BootTransport | null {
  if (isTauri()) return tauriTransport();
  if (import.meta.env.DEV) return devTransport();
  return null;
}

function tauriTransport(): BootTransport {
  const core = () => import("@tauri-apps/api/core");
  return {
    async watch(onStatus) {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<BootStatus>("boot-status", (event) => { onStatus(event.payload); });
      try {
        onStatus(await (await core()).invoke<BootStatus>("boot_status"));
      } catch (error) {
        unlisten();
        throw error;
      }
      return unlisten;
    },
    async retry() {
      return (await core()).invoke<BootStatus>("boot_retry");
    },
    async openLogs() {
      await (await core()).invoke("boot_open_logs");
    },
  };
}

/** How often `pnpm dev`'s status is read. */
export const DEV_POLL_MS = 500;
const DEV_URL = "/__papote/boot";

/** The dev endpoint's answer, checked: it is a local server's, but read as untrusted JSON. */
export function isBootStatus(value: unknown): value is BootStatus {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  const phase = v.phase as Record<string, unknown> | null | undefined;
  return (
    typeof v.seq === "number" &&
    typeof v.attempt === "number" &&
    typeof phase === "object" && phase !== null &&
    (phase.kind === "starting" || phase.kind === "ready" || (phase.kind === "failed" && typeof phase.failure === "object" && phase.failure !== null)) &&
    (v.step === null || v.step === "server" || v.step === "plugins" || v.step === "workspace") &&
    (v.stepElapsedMs === null || typeof v.stepElapsedMs === "number") &&
    Array.isArray(v.log)
  );
}

async function devPost(path: string): Promise<unknown> {
  const response = await fetch(`${DEV_URL}${path}`, { method: "POST", headers: { "X-Papote-Dev": "1" } });
  if (!response.ok) throw new Error(`The dev server answered ${response.status}.`);
  return response.json();
}

function devTransport(): BootTransport {
  return {
    watch(onStatus, onUnavailable) {
      let stopped = false;
      let timer: ReturnType<typeof setTimeout> | undefined;
      const poll = async () => {
        try {
          const response = await fetch(DEV_URL, { cache: "no-store" });
          // Vite alone (`pnpm dev:vite`, or the Tauri dev loop seen from a plain browser): no
          // start-up to watch. Vite's SPA fallback answers an unknown path with index.html and a
          // 200, so an answer that is not JSON counts as no endpoint, like a 404.
          const json = (response.headers.get("content-type") ?? "").includes("application/json");
          if (response.status === 404 || (response.ok && !json)) { onUnavailable(); return; }
          const body: unknown = response.ok ? await response.json() : null;
          if (!stopped && isBootStatus(body)) onStatus(body);
        } catch {
          // Vite restarting: the next poll tries again.
        }
        if (!stopped) timer = setTimeout(() => { void poll(); }, DEV_POLL_MS);
      };
      void poll();
      return Promise.resolve(() => {
        stopped = true;
        clearTimeout(timer);
      });
    },
    async retry() {
      const body = await devPost("/retry");
      if (!isBootStatus(body)) throw new Error("The dev server's answer is not a start-up status.");
      return body;
    },
    async openLogs() {
      await devPost("/open-logs");
    },
  };
}
