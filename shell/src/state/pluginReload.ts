// Reload of the plugins a source holds (Settings › Marketplace › Advanced › Sources; wiki: Plugin
// runtime › As built: Reload): each plugin's `plugin.json` read again, one after the other, then
// what the new manifests ask for beyond the grants, for the person to confirm per workspace with
// `plugin.grantNew`. Pure, so the rules are tested without a page or a socket.

import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import type { RequestView } from "@bindings/RequestView";
import type { PluginSourceReloadResult } from "@bindings/PluginSourceReloadResult";
import { RpcFailure, codes } from "../api/rpc";
import { listWords } from "./pluginAdmin";
import { pc } from "./pluginChangeStrings";
import { reloadedCount, rl } from "./pluginReloadStrings";

/** One plugin's reload: its answer, or why it was refused (the plugin then stays as it was). */
export type ReloadOutcome =
  | { key: string; ok: true; result: PluginReloadResult }
  | { key: string; ok: false; error: string };

/** Something new one plugin asks for in one workspace, waiting for the person's answer. */
export interface NewGrant {
  plugin: string;
  /** Its version as the new manifest says. */
  version: string;
  workspace: string;
  /** Only what is new there, as `plugin.reload` answered it: sent back as is. */
  permissions: PluginPermissions;
  /** The new items in words with their sizes (`ungranted[].requests`): the update card's checkboxes. Absent from an older answer. */
  requests?: readonly RequestView[];
}

/** A grant's key in the confirmation: one plugin in one workspace. */
export const grantKey = (g: Pick<NewGrant, "plugin" | "workspace">): string => `${g.plugin}\n${g.workspace}`;

/**
 * Reloads each key (a plugin's id, or a refused folder's `folder:<name>`), in order and one at a
 * time: each restarts its plugin everywhere it is added. A refusal does not stop the others.
 */
export async function reloadEach(
  keys: readonly string[],
  reload: (key: string) => Promise<PluginReloadResult>,
  nameOf: (key: string) => string,
): Promise<ReloadOutcome[]> {
  const outcomes: ReloadOutcome[] = [];
  for (const key of keys) {
    try {
      outcomes.push({ key, ok: true, result: await reload(key) });
    } catch (error: unknown) {
      outcomes.push({ key, ok: false, error: reloadErrorText(error, nameOf(key)) });
    }
  }
  return outcomes;
}

/** Why one plugin's reload was refused: the server's reason for a manifest it kept out (`-32602`). */
export function reloadErrorText(error: unknown, name: string): string {
  if (!(error instanceof RpcFailure)) return rl("err.other", { plugin: name });
  switch (error.code) {
    case codes.invalidParams:
      return error.message === "" ? rl("err.other", { plugin: name }) : rl("err.invalid", { plugin: name, message: error.message });
    case codes.notFound:
      return rl("err.notFound", { plugin: name });
    case codes.disconnected:
      return pc("rpc.disconnected");
  }
  return error.message === "" ? rl("err.other", { plugin: name }) : rl("err.invalid", { plugin: name, message: error.message });
}

/**
 * The outcomes of `plugin.sourceReload`: each plugin read is one, and each folder it refused (the
 * server's sentence, in `error`, keyed by that sentence) is one that stayed as it was.
 */
export function sourceReloadOutcomes(result: PluginSourceReloadResult): ReloadOutcome[] {
  return [
    ...result.plugins.map((r): ReloadOutcome => ({ key: r.plugin, ok: true, result: r })),
    ...result.refused.map((text): ReloadOutcome => ({ key: text, ok: false, error: text })),
  ];
}

/** The line after a source reload: how many plugins were read again; the refused ones are listed apart. */
export function sourceReloadSummary(outcomes: readonly ReloadOutcome[]): string {
  const read = outcomes.filter((o) => o.ok);
  return outcomes.length === 0 ? rl("row.noPlugin") : reloadedCount(read.length);
}

/** What one answer asks for beyond the grants, one entry per workspace, in the order answered. */
export function newGrantsOfResult(result: PluginReloadResult): NewGrant[] {
  return result.ungranted.map((u) => ({
    plugin: result.plugin,
    version: result.version,
    workspace: u.workspace,
    permissions: u.permissions,
    ...(u.requests !== undefined && u.requests.length > 0 ? { requests: u.requests } : {}),
  }));
}

/** What the reloads ask for beyond the grants, per plugin and workspace, in the order answered. */
export function newGrantsOf(outcomes: readonly ReloadOutcome[]): NewGrant[] {
  return outcomes.flatMap((o) => (o.ok ? newGrantsOfResult(o.result) : []));
}

/**
 * Records each entry the confirmation closed on (`plugin.dismissNew`), one after the other: the
 * server holds a workspace's plugins for one change at a time. Answers those whose dismissal
 * failed; the server still lists them, so they are asked again at the next connection.
 */
export async function dismissEach(left: readonly NewGrant[], dismiss: (g: NewGrant) => Promise<void>): Promise<NewGrant[]> {
  const failed: NewGrant[] = [];
  for (const g of left) {
    try {
      await dismiss(g);
    } catch {
      failed.push(g);
    }
  }
  return failed;
}

/**
 * The grants after `plugin` was reloaded again from the confirmation: its old entries give way to
 * what its new answer asks, at the place of its first entry; the other plugins' stay.
 */
export function replaceGrants(grants: readonly NewGrant[], result: PluginReloadResult): NewGrant[] {
  const at = grants.findIndex((g) => g.plugin === result.plugin);
  const others = grants.filter((g) => g.plugin !== result.plugin);
  const fresh = newGrantsOfResult(result);
  if (at < 0) return [...others, ...fresh];
  const before = grants.slice(0, at).filter((g) => g.plugin !== result.plugin).length;
  return [...others.slice(0, before), ...fresh, ...others.slice(before)];
}

/** The source row's line once a reload is done: how many were read again, and the ones kept as they were. */
export function reloadSummary(outcomes: readonly ReloadOutcome[], nameOf: (key: string) => string): string {
  if (outcomes.length === 0) return rl("row.noPlugin");
  const done = reloadedCount(outcomes.filter((o) => o.ok).length);
  const kept = outcomes.filter((o) => !o.ok).map((o) => nameOf(o.key));
  return kept.length === 0 ? done : `${done} ${rl("row.kept", { plugins: listWords(kept) })}`;
}

/** How a `plugin.grantNew` failed: `changed` offers to reload again; the rest are said. */
export interface GrantFailure {
  kind: "changed" | "busy" | "other";
  text: string;
}

export function grantFailureOf(error: unknown, name: string, workspaceName: string): GrantFailure {
  if (error instanceof RpcFailure) {
    // `plugin.grantNew`'s only `-32002` is `changed`: what is new is no longer what was shown.
    if (error.code === codes.conflict) return { kind: "changed", text: rl("dlg.changed", { plugin: name }) };
    if (error.code === codes.busy) return { kind: "busy", text: pc("rpc.busy", { workspace: workspaceName }) };
    if (error.code === codes.disconnected) return { kind: "other", text: pc("rpc.disconnected") };
    if (error.code === codes.notFound) return { kind: "other", text: rl("dlg.notAdded", { plugin: name, workspace: workspaceName }) };
  }
  const message = error instanceof Error ? error.message : "";
  return { kind: "other", text: rl("dlg.failed", { plugin: name, message }) };
}
