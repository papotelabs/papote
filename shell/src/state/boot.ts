// The boot screen's logic, as pure functions (no Solid, no DOM) so it can be tested: which status
// to keep, what the status line says, when a step is "taking longer than usual", and how the
// details log reads. The app's contract: crates/papote-app/src/boot_status.rs (`BootStatus`).

import type { BootLogLine } from "@bindings/BootLogLine";
import type { BootStatus } from "@bindings/BootStatus";
import type { BootStep } from "@bindings/BootStep";

/** How long one step may last before the screen says it is taking longer than usual. */
export const SLOW_MS = 15_000;

/** Statuses may arrive out of order (an event and a command's answer): the highest `seq` wins. */
export function keepNewest(current: BootStatus | null, next: BootStatus): BootStatus {
  return current === null || next.seq > current.seq ? next : current;
}

/**
 * When the current step began, on the `performance.now()` clock. The app says how long the step
 * has lasted; before the server's first step (no step, no elapsed time) the shell counts from
 * when it first saw that state, kept across statuses of the same attempt.
 */
export function stepStart(prev: { status: BootStatus; start: number } | null, next: BootStatus, now: number): number {
  if (next.stepElapsedMs !== null) return now - next.stepElapsedMs;
  if (prev !== null && prev.status.step === next.step && prev.status.attempt === next.attempt) return prev.start;
  return now;
}

const STEP_TEXT: Record<BootStep, string> = {
  server: "Starting the server…",
  plugins: "Loading plugins…",
  workspace: "Opening your workspace…",
};

/** The status line: the step under way, the plugins counted when the app counts them. */
export function stepText(status: BootStatus | null): string {
  // Before the first step the app is starting the server's process: the same words.
  const step = status?.step ?? "server";
  const text = STEP_TEXT[step];
  const progress = status?.progress;
  return step === "plugins" && progress ? `${text} ${progress.done} of ${progress.total}` : text;
}

/** Whether the start has spent longer than `SLOW_MS` on one step. */
export function isSlow(status: BootStatus | null, start: number, now: number): boolean {
  return status?.phase.kind === "starting" && now - start >= SLOW_MS;
}

const pad = (n: number, width = 2) => String(n).padStart(width, "0");

/** `HH:MM:SS.mmm` in local time. */
export function clockTime(atMs: number): string {
  const d = new Date(atMs);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

/** The widest source, "workspace": the texts line up after it. */
const SOURCE_WIDTH = 9;

/** One line of the details log: `HH:MM:SS.mmm  source     text`. */
export function formatLogLine(line: Pick<BootLogLine, "atMs" | "source" | "text">): string {
  return `${clockTime(line.atMs)}  ${line.source.padEnd(SOURCE_WIDTH)}  ${line.text}`;
}

/** The last line of the log while a step waits on something: what, and for how long, live. */
export function waitingLine(source: BootStep, text: string, sinceMs: number, elapsedMs: number): string {
  const seconds = Math.max(0, Math.floor(elapsedMs / 1000));
  return formatLogLine({ atMs: sinceMs, source, text: `${text} waiting… ${seconds} s` });
}

/** The failure's sentence after "Papote couldn't start:"; the reason ends with a period already. */
export function failureReason(status: BootStatus | null): string | null {
  return status?.phase.kind === "failed" ? status.phase.failure.reason : null;
}
