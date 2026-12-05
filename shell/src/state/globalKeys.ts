// The system-wide keys of `global: true` commands, in the desktop app (wiki: Screenshot plugin,
// "5. Shell: wiring the key"; decision 5). The keymap knows each command's keys now, the person's
// overrides included; this keeps the app's registrations (`global_key_set`) the same as what the
// workspace on screen wants:
//
// - a command of an added plugin whose grant holds `globalKey`, and whose `when` holds, has its
//   first key registered under `<plugin>.<command>`;
// - a rebind or a Reset moves it; a cleared key, a removed or failed plugin, or another workspace
//   on screen releases it.
//
// A key another program holds answers `taken`: the person is told once, and the keymap's binding
// still works in the page. A press arrives as the app's `global-key` event, with the screen it
// captured first; `handleGlobalKey` runs the command as the keymap would, with `source: "global"`
// and the capture's handle in the notice, the picture kept by the shell for that plugin alone.
// Pure but for the bridge and the reports it is given, so it is tested with them faked.

import type { CaptureInfo } from "@bindings/CaptureInfo";
import { commandKey, keysOf, type Overrides } from "../keys/keymap";
import { captureErrorOf, captureInfoOf } from "../capture/screen";
import type { RunnableCommand } from "./keymap";
import type { TauriBridge } from "./tauriBridge";

/** The app's event for a system-wide press. */
export const GLOBAL_KEY_EVENT = "global-key";

/** One key the workspace on screen wants held system-wide. */
export interface WantedKey {
  /** One binding, as the keymap writes it (`Alt+P`). */
  keys: string;
  /** The command's title, for a report. */
  title: string;
}

/** Whether `c` is a command whose key may be system-wide here. */
function isGlobal(c: RunnableCommand): boolean {
  return c.def.global === true && c.plugin?.host.includes("globalKey") === true && c.plugin.added !== null;
}

/** The keys to hold, by `<plugin>.<command>`: each global command's first key now; none when cleared. */
export function wantedGlobalKeys(commands: readonly RunnableCommand[], overrides: Overrides): Map<string, WantedKey> {
  const out = new Map<string, WantedKey>();
  for (const c of commands) {
    if (!isGlobal(c)) continue;
    const keys = keysOf(c.def, overrides)[0];
    if (keys !== undefined) out.set(commandKey(c.def.owner, c.def.id), { keys, title: c.def.title });
  }
  return out;
}

/** What the sync tells the person. */
export interface GlobalKeyReports {
  /** Another program holds `keys`: it works only while Papote is in front. */
  taken(keys: string, title: string): void;
  /** The app refused for another reason, in its words. */
  failed(title: string, reason: string): void;
}

export interface GlobalKeySync {
  /** Brings the app's keys to `wanted`; settles when every call it needed has answered. */
  apply(wanted: ReadonlyMap<string, WantedKey>): Promise<void>;
}

/**
 * Keeps the app's registrations equal to the last `wanted`, one call at a time, in order: a
 * change made while a call is under way is taken up when it answers. A key that failed or was
 * taken is not asked again until what is wanted for it changes.
 */
export function createGlobalKeySync(bridge: () => Promise<TauriBridge>, reports: GlobalKeyReports): GlobalKeySync {
  /** What was last asked of the app, by id: the key (held, or taken by another program). */
  const asked = new Map<string, WantedKey>();
  /** `taken` already said, by id and key, so a workspace switch back does not say it again. */
  const toldTaken = new Set<string>();
  let latest: ReadonlyMap<string, WantedKey> = new Map();
  let running: Promise<void> | null = null;

  const nextStep = (): { id: string; want: WantedKey | null; title: string } | null => {
    for (const [id, was] of asked) {
      const want = latest.get(id);
      if (want?.keys !== was.keys) return { id, want: want ?? null, title: was.title };
    }
    for (const [id, want] of latest) if (!asked.has(id)) return { id, want, title: want.title };
    return null;
  };

  const drain = async () => {
    for (let step = nextStep(); step !== null; step = nextStep()) {
      const { id, want, title } = step;
      if (want === null) asked.delete(id);
      else asked.set(id, want);
      try {
        const answer = await (await bridge()).invoke<unknown>("global_key_set", { id, keys: want?.keys ?? null });
        if (answer === "taken" && want !== null && !toldTaken.has(`${id}\n${want.keys}`)) {
          toldTaken.add(`${id}\n${want.keys}`);
          reports.taken(want.keys, title);
        }
      } catch (error) {
        reports.failed(title, error instanceof Error ? error.message : String(error));
      }
    }
  };

  return {
    apply(wanted) {
      latest = wanted;
      running ??= drain().finally(() => { running = null; });
      return running;
    },
  };
}

/** What a press needs of the shell. */
export interface GlobalKeyDeps {
  /** The workspace on screen, and the commands the keymap runs there. */
  workspace: string | null;
  commands: readonly RunnableCommand[];
  /** Where the press runs the command from, as the keymap's context says it. */
  context: () => Record<string, unknown>;
  /** Keeps the picture for the plugin whose key it was. */
  hold: (workspace: string, plugin: string, info: CaptureInfo) => void;
  /** The press counts as the person's input (the gesture `ui-capture` asks for). */
  noteInput: () => void;
  /** The app could not capture the screen: said to the person. */
  failed: (title: string, message: string) => void;
}

/**
 * A `global-key` event: runs its command, as the keymap would, with `source: "global"` and the
 * capture's handle. A press for a command the workspace on screen no longer has does nothing (the
 * app drops its picture after 30 s). On `unsupported` the command runs without a capture, and
 * `ui-capture` takes the window; on another failure the person is told and nothing opens.
 * Answers whether a command ran.
 */
export function handleGlobalKey(payload: unknown, deps: GlobalKeyDeps): boolean {
  if (typeof payload !== "object" || payload === null) return false;
  const p = payload as Record<string, unknown>;
  const workspace = deps.workspace;
  if (typeof p.id !== "string" || workspace === null) return false;
  const found = deps.commands.find((c) => isGlobal(c) && commandKey(c.def.owner, c.def.id) === p.id);
  if (found === undefined) return false;
  const capture = captureInfoOf(p.capture);
  const error = capture === null ? captureErrorOf(p.error) : null;
  if (error !== null && error.code !== "unsupported") {
    deps.failed(found.def.title, error.message);
    return false;
  }
  deps.noteInput();
  if (capture !== null) deps.hold(workspace, found.def.owner, capture);
  void found.run(deps.context(), "global", capture?.handle);
  return true;
}
