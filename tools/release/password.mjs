// The update key's password: TAURI_SIGNING_PRIVATE_KEY_PASSWORD when set, else asked in the
// terminal with nothing echoed. It is only ever passed on, in a child's environment: never
// printed, logged, written to a file or put on a command line.

import { fail } from "../release-common/common.mjs";

/**
 * Reads one line from a TTY `input` in raw mode, echoing nothing; Backspace erases, Ctrl+C
 * and Ctrl+D (on an empty line) cancel. The prompt goes to `output`.
 * @param {string} question
 * @param {NodeJS.ReadStream} input
 * @param {NodeJS.WritableStream} output
 * @returns {Promise<string>}
 */
export function askHidden(question, input, output) {
  return new Promise((resolve, reject) => {
    let value = "";
    const done = (/** @type {Error | null} */ error) => {
      input.setRawMode(false);
      input.pause();
      input.removeListener("data", onData);
      output.write("\n");
      if (error) reject(error);
      else resolve(value);
    };
    const onData = (/** @type {Buffer | string} */ chunk) => {
      for (const ch of String(chunk)) {
        if (ch === "\r" || ch === "\n") return done(null);
        if (ch === "\u0003" || (ch === "\u0004" && value === "")) return done(new Error("cancelled"));
        if (ch === "\u007f" || ch === "\b") value = [...value].slice(0, -1).join("");
        else if (ch >= " ") value += ch;
      }
    };
    output.write(question);
    input.setRawMode(true);
    input.setEncoding("utf8");
    input.on("data", onData);
    input.resume();
  });
}

/**
 * The update key's password, from `env` or asked hidden on `input`. Refuses when there is no
 * terminal to ask in (Git Bash's mintty without winpty), saying what to do instead.
 * @param {NodeJS.ProcessEnv} env
 * @param {NodeJS.ReadStream} [input]
 * @param {NodeJS.WritableStream} [output]
 */
export async function updateKeyPassword(env, input = process.stdin, output = process.stderr) {
  const given = env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  if (given !== undefined) return given;
  if (!input.isTTY || typeof input.setRawMode !== "function") {
    fail(
      "TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set and there is no terminal to ask it in. " +
        "In Git Bash run the script through `winpty node …`, or set the variable first with " +
        "`read -rsp 'Update key password: ' TAURI_SIGNING_PRIVATE_KEY_PASSWORD && export TAURI_SIGNING_PRIVATE_KEY_PASSWORD` " +
        "(see tools/release/README.md).",
    );
  }
  try {
    return await askHidden("Update key password (not shown): ", input, output);
  } catch {
    return fail("no password given");
  }
}
