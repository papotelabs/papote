// File roots a plugin asks for that it cannot start with on this machine (`unusableHere` of the add
// card, the add plan, the store page and a listed plugin), as the core judges them: `os`, a literal
// path this OS cannot hold (`/opt/tool` on Windows); `appData`, a root reaching Papote's own data;
// `noHome`, a `${home}` root (or one under it) of a wasm plugin on a machine with no home folder;
// `noFolder`, a `${workspace}` root (or one under it) of a wasm plugin while the workspace has no
// folder (precedence os > appData > noHome > noFolder, the core's: one reason per root reaches the
// shell, which never ranks them). The core is the one source of all four:
// the shell has no rule of its own, so a native plugin is never flagged. `plugin.details` has no
// workspace and never carries `noFolder`: the store page reads the plugin's `PluginView` instead
// whenever the workspace lists it, added or not, as the Marketplace card does.
// The core matches nothing for us: `root` is the root as the permissions write it, so a warning is
// put beside the chip or line that shows that same text.

import type { UnusableReason } from "@bindings/UnusableReason";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { cantStartText } from "./pluginCountStrings";

/** The OS the shell runs on, as said to the person; null when the user agent does not say. */
export type HostOs = "Windows" | "macOS" | "Linux";

/** From a user agent string (the shell and the sidecar run on the same machine). */
export function hostOsOf(userAgent: string): HostOs | null {
  if (/windows/i.test(userAgent)) return "Windows";
  if (/mac os|macintosh/i.test(userAgent)) return "macOS";
  if (/linux|x11/i.test(userAgent)) return "Linux";
  return null;
}

/** This shell's OS, read once. */
export const HOST_OS: HostOs | null = typeof navigator === "undefined" ? null : hostOsOf(navigator.userAgent);

/** Beside a root the core flags `noFolder`. */
export const NO_FOLDER_TEXT = "Set this workspace's folder first: the plugin can't start without it";

/** Beside a root the core flags `noHome`. */
export const NO_HOME_TEXT = "Can't be used: this machine has no home folder";

/** What a root's reason is called beside it. */
export function unusableText(reason: UnusableReason, os: HostOs | null = HOST_OS): string {
  switch (reason) {
    case "os":
      return `Can't be used on ${os ?? "this system"}`;
    case "appData":
      return "Refused: it would reach Papote's own data";
    case "noHome":
      return NO_HOME_TEXT;
    case "noFolder":
      return NO_FOLDER_TEXT;
  }
}

/** Every reason this shell can name; an entry with any other is dropped by unusableList. */
const REASONS: ReadonlySet<unknown> = new Set<UnusableReason>(["os", "appData", "noHome", "noFolder"]);

function isReason(value: unknown): value is UnusableReason {
  return REASONS.has(value);
}

/**
 * The entries of a `unusableHere` field, read defensively: a card written before the field
 * existed has none, and an entry that is not `{ root: string, reason: UnusableReason }` is
 * dropped rather than drawn. Duplicates of a root keep the first.
 */
export function unusableList(value: unknown): UnusableRoot[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: UnusableRoot[] = [];
  for (const entry of value as unknown[]) {
    if (typeof entry !== "object" || entry === null) continue;
    const root: unknown = (entry as { root?: unknown }).root;
    const reason: unknown = (entry as { reason?: unknown }).reason;
    if (typeof root !== "string" || !isReason(reason) || seen.has(root)) continue;
    seen.add(root);
    out.push({ root, reason });
  }
  return out;
}

/** What is said beside one file root: `folder` (the core's `noFolder`) gets the link to the setting. */
export type RootNote = { kind: "unusable"; text: string } | { kind: "folder"; text: string };

/** The note beside the root written `root`, from the core's verdict only; null when usable. */
export function rootNote(roots: readonly UnusableRoot[], root: string, os: HostOs | null = HOST_OS): RootNote | null {
  const hit = roots.find((r) => r.root === root);
  if (!hit) return null;
  return { kind: hit.reason === "noFolder" ? "folder" : "unusable", text: unusableText(hit.reason, os) };
}

/** The roots that no shown value matches by text: still named, on a line of their own. */
export function unmatched(roots: readonly UnusableRoot[], shown: readonly string[]): UnusableRoot[] {
  const texts = new Set(shown);
  return roots.filter((r) => !texts.has(r.root));
}

/** The roots a folder would not fix (`os`, `appData`, `noHome`): what "can't start while it asks for" is about. */
export function blockingRoots(roots: readonly UnusableRoot[]): UnusableRoot[] {
  return roots.filter((r) => r.reason !== "noFolder");
}

/** Whether the core says it needs this workspace's folder, which is not set. */
export function needsFolder(roots: readonly UnusableRoot[]): boolean {
  return roots.some((r) => r.reason === "noFolder");
}

/** The line under the plugin's file roots: it cannot start while it asks for them. */
export function cantStartLine(name: string, count: number): string {
  return cantStartText(name, count);
}

/** After a root in a listed plugin's line: why it is blocking (not `noFolder`, which has its own line). */
function blockingClause(reason: UnusableReason, os: HostOs | null): string {
  switch (reason) {
    case "os":
      return `can't be used on ${os ?? "this system"}`;
    case "appData":
      return "would reach Papote's own data";
    case "noHome":
      return "needs a home folder this machine doesn't have";
    case "noFolder":
      return "needs this workspace's folder";
  }
}

/** One line for a listed plugin (Settings › Marketplace) on its `os`/`appData`/`noHome` roots; null when none. */
export function pluginLine(
  roots: readonly UnusableRoot[],
  added: boolean,
  os: HostOs | null = HOST_OS,
): string | null {
  const blocking = blockingRoots(roots);
  if (blocking.length === 0) return null;
  const what = blocking
    .map((r) => `${r.root}, which ${blockingClause(r.reason, os)}`)
    .join("; ");
  return added
    ? `Won't start: it asks for ${what}.`
    : `Would not start here: it asks for ${what}.`;
}

/** A listed plugin's line while the core flags a root `noFolder`; the card adds the link. */
export function folderLine(added: boolean): string {
  return added
    ? "Won't start: it uses this workspace's folder, which is not set."
    : "Would not start here: it uses this workspace's folder, which is not set.";
}

/**
 * The workspace's folder as a snapshot carries it: the path, null when not set (a server older
 * than the field sends none: read as not set), undefined while the snapshot is not there yet.
 */
export function folderOf(snapshot: { workspace: { folder?: string | null } } | undefined): string | null | undefined {
  return snapshot === undefined ? undefined : (snapshot.workspace.folder ?? null);
}

/**
 * A verdict written once (the add card's, frozen when it was proposed; the add plan's, read when
 * the dialog opened) against the live folder: once the workspace has a folder, its `noFolder`
 * entries no longer hold and are dropped. Nothing is added: a folder cleared since is not judged
 * here (the shell has no rule of its own), and while the folder is not known the verdict stands.
 */
export function liveUnusable(roots: readonly UnusableRoot[], folder: string | null | undefined): UnusableRoot[] {
  return typeof folder === "string" ? roots.filter((r) => r.reason !== "noFolder") : [...roots];
}

/**
 * The verdict the store page shows. `plugin.details` has no workspace, so it never says `noFolder`:
 * whenever the page's workspace has a `PluginView` for the plugin, added or not, its
 * `unusableHere` (judged in this workspace, on the grant when added, on the manifest otherwise;
 * kept current) is taken instead, the same verdict the Marketplace card shows. The core never flags
 * a native plugin, so taking it warns none. No view (the list not loaded yet, or the plugin not in
 * it): the details' verdict, without any folder note, which the add dialog's plan gives before adding.
 */
export function storePageUnusable(
  details: unknown,
  view: { unusableHere?: unknown } | undefined,
): UnusableRoot[] {
  if (view !== undefined) return unusableList(view.unusableHere);
  return unusableList(details).filter((r) => r.reason !== "noFolder");
}
