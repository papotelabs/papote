// The rules of Add a source (wiki: Updates and distribution › Sources and the remote catalogue,
// build step 13; mockup settings-marketplace's `#src-add` and `#src-add-local`): which kinds are
// offered, what the address must look like, when the root can be read (`plugin.sourceProbe`) and
// whether an answer is still the one for the form, what Add sends (`plugin.sourceAdd`) and where
// the server's refusal is shown. Pure, so the rules are tested without a page.
//
// The flow: the root is read for the kind, address and root file as they are; a change to any of
// them makes the reading stale, and Add stays off until it is read again. A local folder has no
// root: it is added as it is.

import type { PluginSourceAddParams } from "@bindings/PluginSourceAddParams";
import type { PluginSourceProbeParams } from "@bindings/PluginSourceProbeParams";
import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import type { SourceChannel } from "@bindings/SourceChannel";
import type { SourceKind } from "@bindings/SourceKind";
import type { SourceRefusal } from "@bindings/SourceRefusal";
import { MAX_SOURCE_NAME, badgeProblem, labelProblem } from "./sourceEdit";
import { isOnThisComputer } from "./sourceRows";
import { sx } from "./sourceStrings";

/** A kind the person can add: every one but the Papote catalogue, which is built in. */
export type AddKind = Exclude<SourceKind, "papote-catalogue">;

/** The kinds, in the mockup's order; the first is the form's default. */
export const ADD_KINDS: readonly AddKind[] = ["company-copy", "community-registry", "offline-export", "local-folder"];

/** The kinds the form offers: with Remote marketplace off, those on this computer (the server refuses the rest). */
export function addKindsFor(remote: boolean): readonly AddKind[] {
  return remote ? ADD_KINDS : ADD_KINDS.filter(isOnThisComputer);
}

/** The kind a new form starts on: the company copy, or with Remote marketplace off the local folder. */
export function firstAddKind(remote: boolean): AddKind {
  return remote ? (ADD_KINDS[0] ?? "local-folder") : "local-folder";
}

/** The largest root.json read from a picked file, as the server's limit for a fetched one. */
export const MAX_ROOT_BYTES = 1024 * 1024;

/** Where the root to trust comes from: the address's `metadata/1.root.json`, or a file. */
export type RootFrom = "fetch" | "file";

/** A root.json the person picked, read in the shell: its name, for the words, and its text. */
export interface RootFile {
  name: string;
  text: string;
}

/** What the root is read for: the kind, the trimmed address, and the file's text when one is used. */
export interface ProbeKey {
  kind: AddKind;
  address: string;
  root: string | null;
}

/** The form's fields, as the person left them. */
export interface AddForm {
  kind: AddKind;
  address: string;
  rootFrom: RootFrom;
  rootFile: RootFile | null;
  name: string;
  badge: string;
  channel: SourceChannel;
}

/** A field of the form, where a refusal is shown under. */
export type AddField = "address" | "name" | "badge";

/** Where a refusal goes: under a field, at the foot, the badge's confirmation, or a changed root. */
export type AddPlaced =
  | { at: AddField | "form"; text: string }
  | { at: "confirm"; badge: string }
  | { at: "root-changed"; fingerprint: string };

export function isAddKind(value: string): value is AddKind {
  return (ADD_KINDS as readonly unknown[]).includes(value);
}

/** Whether `kind`'s address is a folder (offline export, local folder) rather than an https URL. */
export function addressIsFolder(kind: AddKind): boolean {
  return kind === "offline-export" || kind === "local-folder";
}

/** Whether `kind` is a repository with a root to read and confirm: all but a local folder. */
export function hasRoot(kind: AddKind): boolean {
  return kind !== "local-folder";
}

/**
 * What is wrong with `address` for `kind`, before asking the server: empty, or for a URL kind
 * not https. A folder is checked by the server (it must be there); so is the rest of a URL.
 */
export function addressProblem(kind: AddKind, address: string): string | null {
  const text = address.trim();
  if (text === "") return addressIsFolder(kind) ? sx("add.emptyFolder") : sx("add.emptyUrl");
  if (addressIsFolder(kind)) return null;
  const lower = text.toLowerCase();
  if (lower.startsWith("http://")) return sx("add.http");
  if (!lower.startsWith("https://") || lower.length <= "https://".length) return sx("add.notUrl");
  return null;
}

/**
 * What the root would be read for now; null when it cannot be: a local folder, an address that
 * does not pass addressProblem, or a root file not chosen yet.
 */
export function probeKeyOf(form: Pick<AddForm, "kind" | "address" | "rootFrom" | "rootFile">): ProbeKey | null {
  if (!hasRoot(form.kind) || addressProblem(form.kind, form.address) !== null) return null;
  if (form.rootFrom === "file" && form.rootFile === null) return null;
  return {
    kind: form.kind,
    address: form.address.trim(),
    root: form.rootFrom === "file" ? form.rootFile?.text ?? null : null,
  };
}

export function sameProbeKey(a: ProbeKey | null, b: ProbeKey | null): boolean {
  if (a === null || b === null) return a === b;
  return a.kind === b.kind && a.address === b.address && a.root === b.root;
}

/** The `plugin.sourceProbe` params for `key`. */
export function probeParams(key: ProbeKey): PluginSourceProbeParams {
  return key.root === null ? { kind: key.kind, address: key.address } : { kind: key.kind, address: key.address, root: key.root };
}

/**
 * The name the field shows: the person's own once they typed one, else the suggestion (the
 * root's reading's, or a local folder's own name), else what is there.
 */
export function nameAfterSuggestion(current: string, touched: boolean, suggested: string | null): string {
  if (touched || suggested === null) return current;
  return suggested;
}

/** The last part of a folder path, either separator, trailing ones ignored. */
export function folderName(path: string): string {
  const parts = path.trim().split(/[\\/]+/).filter((p) => p !== "");
  return parts.at(-1) ?? "";
}

/**
 * Why Add is off, or null. A repository needs a reading of its root for the form as it is now
 * (`probed`); its badge is checked only when the root grants none.
 */
export function addBlocked(form: AddForm, probed: PluginSourceProbeResult | null): string | null {
  if (addressProblem(form.kind, form.address) !== null) return sx("add.fixFirst");
  if (hasRoot(form.kind) && probed === null) return sx("add.readFirst");
  if (labelProblem(form.name, MAX_SOURCE_NAME) !== null) return sx("add.fixFirst");
  if (hasRoot(form.kind) && probed?.badge == null && badgeProblem(form.badge) !== null) return sx("add.fixFirst");
  return null;
}

/**
 * What Add sends. A local folder: kind, name, address alone (no root, never a badge, D17). A
 * repository: the fingerprint shown, the root file's text when one was picked, the channel, and
 * the badge typed (trimmed; none when empty) unless the root grants its own.
 */
export function addParams(form: AddForm, probed: PluginSourceProbeResult | null, confirmBadge: boolean): PluginSourceAddParams {
  const base = { kind: form.kind, name: form.name.trim(), address: form.address.trim() };
  if (!hasRoot(form.kind) || probed === null) return base;
  const params: PluginSourceAddParams = { ...base, rootFingerprint: probed.fingerprint, channel: form.channel };
  if (form.rootFrom === "file" && form.rootFile !== null) params.root = form.rootFile.text;
  const badge = form.badge.trim();
  if (probed.badge === null && badge !== "") params.badge = badge;
  if (confirmBadge) params.confirmBadge = true;
  return params;
}

/**
 * Where a refusal of `sent` is shown. `badge-needs-confirmation` opens the confirmation (the
 * server asks it last, once everything else passed); `root-changed` reads the root again. A
 * `bad-name` names no field: under the name when no badge was sent, else at the foot. `nameOf`
 * gives a saved source's name from its id, for a duplicate.
 */
export function placeAddRefusal(refusal: SourceRefusal, sent: PluginSourceAddParams, nameOf: (id: string) => string): AddPlaced {
  switch (refusal.reason) {
    case "badge-needs-confirmation":
      return { at: "confirm", badge: refusal.badge };
    case "root-changed":
      return { at: "root-changed", fingerprint: refusal.fingerprint };
    case "name-reserved": {
      const at = sent.badge != null && refusal.name === sent.badge && refusal.name !== sent.name ? "badge" : "name";
      return { at, text: sx("edit.reserved", { name: refusal.name }) };
    }
    case "bad-name":
      return { at: sent.badge == null ? "name" : "form", text: refusal.message };
    case "badge-not-allowed":
      return { at: "badge", text: sx("err.badge-not-allowed", { badge: refusal.badge }) };
    case "bad-address":
    case "source-unreachable":
    case "not-a-repository":
      return { at: "address", text: refusal.message };
    case "duplicate":
      return { at: "address", text: sx("add.duplicate", { name: nameOf(refusal.id) }) };
    case "unknown-source":
    case "built-in":
      return { at: "form", text: sx(`err.${refusal.reason}`) };
  }
}

/** The reading of a root: none yet, under way, read (perhaps with a problem), or failed; each for its key. */
export type Probe =
  | { status: "idle" }
  | { status: "reading"; key: ProbeKey }
  | { status: "read"; key: ProbeKey; result: PluginSourceProbeResult }
  | { status: "failed"; key: ProbeKey; text: string };

/** `probe` when it is for the form as it is now (`key`); idle when the form changed since. */
export function probeFor(probe: Probe, key: ProbeKey | null): Probe {
  if (probe.status === "idle") return probe;
  return sameProbeKey(probe.key, key) ? probe : { status: "idle" };
}

/** Whether `key` needs reading: nothing for it is read, under way or failed yet. */
export function needsProbe(probe: Probe, key: ProbeKey | null): boolean {
  return key !== null && probeFor(probe, key).status === "idle";
}
