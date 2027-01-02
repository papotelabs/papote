// Parts of the Changes pane (pane.ts) drawn from what it holds, with no state of their own: the
// counts under the branch, the filter field, Push, the note under the commit box, what a refused
// commit or a push came to, and the message field's rows.

import { el, fail, insert, remove, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import type { ChangesOk, EditRefusal, Pushed } from "../shared/types.ts";
import { COMMIT_ADVICE } from "./commitRules.ts";
import type { Words } from "./strings.ts";

/** How long the filter waits after a key before it reads the repository again. */
const FILTER_DELAY_MS = 250;

/** What the last write came to, under the commit box (a failure is a toast); `publish`: offer to publish the branch. */
export interface Note {
  tone: "success" | "warning";
  text: string;
  publish?: boolean;
  /** A link to the setting that would let the write run. */
  settings?: string;
}

/** The Git plugin's settings at the commit author's name. */
export const AUTHOR_SETTINGS = "papote:settings/plugins/plugin/git#setting-userName";

/** The commit message's rows: two at compact size, where three left the list of files 4.5 rem under the box; three wider. */
export function messageRows(size: ViewSize): number {
  return size === "compact" ? 2 : 3;
}

/** The records that put `node` in place of the child at `index` of `parent`. */
export function replace(parent: ElementNode, index: number, node: ElementNode): MutationRecord[] {
  return [remove(parent, index), insert(parent, index, node)];
}

/** How many files changed, or matched the filter, and whether the list holds them all. */
export function fileCounts(w: Words, changes: ChangesOk, filter: string): ElementNode[] {
  if (changes.files === 0) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("nothingChanged")])];
  const out: ElementNode[] = [];
  const shown = filter.trim();
  if (shown !== "" && changes.matched === 0) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("noMatch", { filter: shown })]));
  else if (shown !== "") out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("matchedOf", { matched: changes.matched, total: changes.files })]));
  else out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.plural("files", changes.files)]));
  if (changes.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("listedOf", { listed: changes.listed, total: changes.matched })]));
  if (changes.more) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("moreThan")]));
  return out;
}

/** What the last write came to, or that one is running; Publish branch when push found no upstream. */
export function feedback(w: Words, busy: boolean, note: Note | null, publish: () => void): ElementNode<"ui-stack"> {
  const nodes: ElementNode[] = [];
  if (busy) nodes.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("working")]));
  else if (note !== null) {
    nodes.push(el("ui-text", { tone: note.tone, size: "small" }, [note.text]));
    if (note.publish) nodes.push(el("ui-row", {}, [el("ui-button", { size: "small", icon: "upload", tone: "primary" }, [w.t("publish")], { press: publish })]));
    if (note.settings !== undefined) nodes.push(el("ui-row", {}, [el("ui-link", { href: note.settings }, [w.t("openAuthorSettings")])]));
  }
  return el("ui-stack", { gap: 1 }, nodes);
}

/** The filter field: `typed` at each key, `reload` once the typing pauses (each read runs git a few times). */
export function filterField(w: Words, value: string, typed: (value: string) => void, reload: () => void): ElementNode<"ui-text-field"> {
  let typing: ReturnType<typeof setTimeout> | null = null;
  return el("ui-text-field", { label: w.t("filterLabel"), placeholder: w.t("filterPlaceholder"), value }, [], {
    input: ({ value: text }) => {
      typed(text);
      if (typing !== null) clearTimeout(typing);
      typing = setTimeout(() => {
        typing = null;
        reload();
      }, FILTER_DELAY_MS);
    },
  });
}

/** The Push button (nothing when there is no branch to push; off, and why, with no remote); a slot, so it can change in place. */
export function pushSlot(w: Words, changes: ChangesOk, busy: boolean, push: () => void): ElementNode<"ui-row"> {
  if (changes.branch === null || changes.detached || changes.unborn) return el("ui-row", { gap: 1 }, []);
  const label = changes.ahead ? w.t("pushAhead", { count: changes.ahead }) : w.t("push");
  // An older backend does not say: Push stays on, and the push says why it failed.
  const noRemote = changes.hasRemote === false;
  const button = el("ui-button", { size: "small", icon: "arrow-up", disabled: busy || noRemote }, [label], { press: push });
  const why = noRemote ? [el("ui-text", { size: "small", emphasis: "low" }, [w.t("pushNoRemote")])] : [];
  return el("ui-row", { gap: 1, align: "center", wrap: true }, [button, ...why]);
}

/**
 * A refused commit: what to do before committing stays under the box until the next write, with the
 * setting it needs (the note answered); git itself failing (a timeout, a lock) is a danger toast, git's
 * sentence the cause Investigate hands over (null answered).
 */
export function commitRefused(w: Words, refusal: EditRefusal): Note | null {
  const said = w.maybe(`edit.${refusal.reason}`, refusal.message);
  if (!COMMIT_ADVICE.has(refusal.reason)) {
    fail(said, refusal.message === "" ? { id: "git-commit" } : { id: "git-commit", cause: refusal.message });
    return null;
  }
  return { tone: "warning", text: said, ...(refusal.reason === "no-identity" ? { settings: AUTHOR_SETTINGS } : {}) };
}

/** What a push that worked says. */
export function pushedText(w: Words, answer: Pushed): string {
  const upstream = answer.upstream ?? `${answer.remote}/${answer.branch}`;
  return answer.upToDate ? w.t("upToDate") : w.t(answer.newBranch ? "published" : "pushed", { branch: answer.branch, upstream });
}
