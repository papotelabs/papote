// The fake build the Log tab's Generate button writes through `logAppender`: what a program would
// print, as steps the view plays with a pause between some (the progress line moves). Program
// output, not the tab's words: it is not translated, as a real build's output is not. Each step
// covers a feature of `ui-log` (wiki: Log widget): built lines with a level, a `system` prompt, raw
// text split by the widget, a `\r` progress line that overwrites itself, `ESC [ 2 K`, the sixteen
// colours, 256 colours and true colour, text styles, a tab, and links (stage L2): an `https:` URL, a
// loopback `http:` one, a LAN `http:` one left as text, paths relative to the log's `cwd` (the
// plugin's folder, as if the build ran there), one that climbs above the workspace, and a Windows
// absolute one. The view stamps each step's `ts` when it writes it, so the steps themselves are
// fixed.

import type { LogLine, LogStream } from "@papote/plugin/view";

export type BuildStep =
  | { kind: "lines"; lines: LogLine[] }
  | { kind: "write"; text: string; stream?: LogStream }
  | { kind: "wait"; ms: number };

const ESC = "\x1b[";
const sgr = (codes: string, text: string) => `${ESC}${codes}m${text}${ESC}0m`;

/** How many frames the progress line has, and the pause between two. */
export const PROGRESS_FRAMES = 10;
export const PROGRESS_STEP_MS = 60;

/** The dev server's addresses: a loopback one, a link, and a LAN one, which stays text. */
export const LOCAL_URL = "http://localhost:5173/";
export const NETWORK_URL = "http://192.168.1.20:5173/";
/** A page of the docs: an `https:` link. */
export const DOCS_URL = "https://vite.dev/guide/build.html";
/** Paths the build names, relative to the log's `cwd` (`plugins/demo`): a file of the plugin, one of
 * the repository above it, one that climbs out of the workspace, and an absolute Windows one. */
export const PLUGIN_PATH = "views/tab.ts:12:3";
export const REPO_PATH = "../../crates/papote-core/src/lib.rs:12:5";
export const OUTSIDE_PATH = "../../../shared/loader.js:3:1";
export const WINDOWS_PATH = String.raw`C:\projects\papote\plugins\demo\scripts\build-backend.mjs:10:5`;

/** One frame of the progress line, `done` of {@link PROGRESS_FRAMES}. */
export function progressFrame(done: number): string {
  const bar = "#".repeat(done) + ".".repeat(PROGRESS_FRAMES - done);
  const percent = String(Math.round((done / PROGRESS_FRAMES) * 100)).padStart(3);
  return `transforming [${bar}] ${percent}%`;
}

/** The sixteen ANSI colours side by side, the normal eight then the bright eight. */
function palette(): string {
  const codes = [30, 31, 32, 33, 34, 35, 36, 37, 90, 91, 92, 93, 94, 95, 96, 97];
  return `palette ${codes.map((c) => sgr(String(c), String(c))).join(" ")}`;
}

/** Build `run`'s steps: an odd run fails with an error, an even one succeeds. */
export function buildSteps(run: number): BuildStep[] {
  const fails = run % 2 === 1;
  const steps: BuildStep[] = [
    { kind: "lines", lines: [{ text: "$ pnpm build", stream: "system" }] },
    { kind: "write", text: `${sgr("1", "vite")} v6.0.0 ${sgr("32", "building for production...")}\n` },
    // A line drawn, then erased whole and written again on the same line.
    { kind: "write", text: `cleaning dist/ ...${ESC}2K\r${sgr("2", "dist/ cleaned")}\n` },
    { kind: "write", text: progressFrame(0) },
  ];
  for (let done = 1; done <= PROGRESS_FRAMES; done += 1) {
    steps.push({ kind: "wait", ms: PROGRESS_STEP_MS }, { kind: "write", text: `\r${progressFrame(done)}` });
  }
  steps.push(
    { kind: "write", text: "\n" },
    { kind: "lines", lines: [
      { text: `${sgr("2", "✓")} 128 modules transformed.`, level: "info" },
      { text: `${sgr("38;5;208", "dist/assets/index.js")}  ${sgr("2", "142.31 kB │ gzip: 45.12 kB")}` },
      { text: `${sgr("38;2;120;200;255", "dist/assets/index.css")}  ${sgr("2", "18.04 kB │ gzip: 4.40 kB")}` },
      { text: `styles ${sgr("1", "bold")} ${sgr("2", "dim")} ${sgr("3", "italic")} ${sgr("4", "underline")} ${sgr("9", "strike")} ${sgr("7", "reverse")}` },
      { text: palette() },
      { text: `${sgr("33", "warning")}: unused import \`Button\` --> ${PLUGIN_PATH}`, level: "warn" },
      { text: `${sgr("2", "hint")}: chunk sizes are explained at ${DOCS_URL}` },
    ] },
  );
  if (fails) {
    steps.push(
      { kind: "lines", lines: [
        { text: `${sgr("1;31", "error")} TS2322: Type 'string' is not assignable to type 'number'. --> ${REPO_PATH}`, level: "error", stream: "stderr" },
        { text: `\tat compile (${WINDOWS_PATH})`, stream: "stderr" },
        { text: `\tat load (${OUTSIDE_PATH})`, stream: "stderr" },
        { text: `${sgr("31", "✗ Build failed in 1.24 s")} (1 error, 1 warning)`, level: "error" },
      ] },
    );
  } else {
    steps.push({ kind: "lines", lines: [{ text: `${sgr("32", "✓ built in 1.24 s")} (1 warning)`, level: "info" }] });
  }
  steps.push({ kind: "lines", lines: [
    { text: "serving the last good build:", stream: "system" },
    { text: `  ${sgr("32", "➜")}  ${sgr("1", "Local")}:   ${sgr("36", LOCAL_URL)}` },
    { text: `  ${sgr("32", "➜")}  ${sgr("1", "Network")}: ${NETWORK_URL}` },
  ] });
  return steps;
}
