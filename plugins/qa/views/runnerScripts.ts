// The Runner's script names, which the scenario form offers in its "Runner script" field. The
// backend's `runnerScripts` asks them through QA's slot `qa.scripts`, which the Runner fills
// (backend/src/runner_scripts.rs): QA never reads the Runner's file. They are read again each
// time the form opens, so a script written since shows. Nothing here is ever told the person:
// without the Runner, or when the call fails, there are no names and the field stays free text.

import { call } from "@papote/plugin/view";

/** The most names kept, as the backend keeps them. */
const MOST = 500;

/** The names of `answer` (`{ names }`), checked; anything else is none. */
export function namesOf(answer: unknown): string[] {
  const names = (answer as { names?: unknown } | null)?.names;
  if (!Array.isArray(names)) return [];
  return names.filter((n): n is string => typeof n === "string" && n !== "").slice(0, MOST);
}

/** The names last read, and reading them again. */
export class ScriptNames {
  /** The names the form offers now. */
  names: readonly string[] = [];
  private asked = 0;

  /** Reads the names again; `then` gets them, unless a later read was asked meanwhile. A failure keeps no names. */
  read(then: (names: readonly string[]) => void): void {
    const seq = ++this.asked;
    const done = (names: string[]): void => {
      if (seq !== this.asked) return;
      this.names = names;
      then(names);
    };
    call("runnerScripts", {}).then((answer) => done(namesOf(answer)), () => done([]));
  }
}
