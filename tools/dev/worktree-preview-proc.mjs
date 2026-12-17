// Processes and ports for worktree-preview.mjs: whether a pid lives, ending a process tree, a free
// port, and whether a page answers. Node built-ins only.

import { spawnSync } from "node:child_process";
import { createServer } from "node:net";
import { join } from "node:path";

export const SYSTEM32 = join(process.env.SystemRoot ?? "C:\\Windows", "System32");

/** Whether process `pid` exists (one we may not signal counts). @param {number} pid */
export function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e instanceof Error && "code" in e && e.code === "EPERM";
  }
}

/**
 * Ends a process and every process it started: taskkill /T on Windows (by its absolute path, PATH
 * may lack System32), SIGTERM elsewhere.
 * @param {import("node:child_process").ChildProcess} child
 */
export function killTree(child) {
  if (child.exitCode !== null || child.pid === undefined) return;
  if (process.platform === "win32") {
    spawnSync(join(SYSTEM32, "taskkill.exe"), ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
  } else child.kill("SIGTERM");
}

/** A port nothing listens on now, on 127.0.0.1. @returns {Promise<number>} */
export function freePort() {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.once("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const a = s.address();
      s.close(() => (a && typeof a === "object" ? resolve(a.port) : reject(new Error("no port"))));
    });
  });
}

/** Whether `http://127.0.0.1:<port>/` answers 2xx within about 10 s. @param {number} port */
export async function pageAnswers(port) {
  for (let i = 0; i < 20; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/`, { signal: AbortSignal.timeout(5000) });
      if (r.ok) return true;
    } catch { /* not yet */ }
    await new Promise((r) => setTimeout(r, 500));
  }
  return false;
}
