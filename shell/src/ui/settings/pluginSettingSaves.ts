// The saves of a plugin's settings page (PluginSettings.tsx), each setting at once on its own
// (state/fieldSaves.ts): a draft checked as the form can (state/pluginSettings.ts `parseDraft`),
// sent with `plugin.settings.set` unless it is the value in use, its answer the new page. A folder
// of this computer refused `needs-grant` asks the person (state/folderSetting.ts, the page's
// FolderGrantDialog); a decline leaves it unsaved, said on its field. When the page moved on to
// another workspace (or closed) before the answer came, nothing is asked: the save is declined and
// said in a toast naming the place it was for. Reset to default (and Discard, the same call) and
// Approve go through the same queue, as the field's newest commit.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { Accessor } from "solid-js";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf } from "../../state/client";
import { createFieldSaves, type FieldOutcome, type SaveAt } from "../../state/fieldSaves";
import { saveSetting, settingsRefusalOf, type FolderGrantAsk, type SettingSave } from "../../state/folderSetting";
import { approvePluginSetting, resetPluginSetting, savePluginSetting } from "../../state/plugins";
import { fieldKindOf, parseDraft, sameValue, type Draft } from "../../state/pluginSettings";
import { st } from "./pluginSettingsStrings";
import { lostToast } from "./SaveStatus";
import { sst } from "./saveStatusStrings";

/** Where a page's saves go: the plugin in a workspace, with the schema and values it showed then. */
export interface PluginPlace {
  workspace: string;
  workspaceName: string;
  plugin: string;
  pluginName: string;
  schema: Readonly<Record<string, SettingSchema>>;
  values: Record<string, unknown>;
}

type Values = Record<string, unknown>;
type At = SaveAt<PluginPlace, Values>;

/** The person said no to the grant a machine folder's save needs. */
class Declined extends Error {}

/** The page moved on (another workspace, or closed) before the grant could be asked: it was not asked. */
class PageMoved extends Error {}

/**
 * A refusal that is the field's own: a value the schema refuses, a machine folder whose item is
 * blocked, a value the file holds waiting for approval (the core never saves over it).
 */
function fieldErrorOf(error: unknown, value: unknown, plugin: string): string | null {
  if (error instanceof PageMoved) return st("grant.moved");
  if (error instanceof Declined) return st("grant.declined");
  if (error instanceof RpcFailure && error.code === codes.invalidParams) return error.message;
  const reason = settingsRefusalOf(error)?.reason;
  if (reason === "blocked") return st("field.blocked", { folder: String(value), plugin });
  if (reason === "awaiting-approval") return st("field.awaitingApproval");
  return null;
}

export function createPluginSaves(opts: {
  place: Accessor<PluginPlace>;
  /** Asks the person for the grant a save of `place` needs; only called while the page still shows that place. */
  confirmGrant: (ask: FolderGrantAsk, place: PluginPlace) => Promise<boolean>;
  /** A save's answer, the page now, for the place it was made for. */
  answered: (place: PluginPlace, page: SettingsPage, granted: boolean) => void;
  onPlace: () => void;
}) {
  /** Runs `call` in the queue, `set` shown meanwhile; its page is answered and its value for `key` laid over. */
  const sendPage = async (at: At, key: string, set: Values, value: unknown, call: () => Promise<SettingSave>): Promise<FieldOutcome> => {
    const out: { done?: SettingSave } = {};
    try {
      await at.send(set, async () => {
        out.done = await call();
        if (out.done.status === "declined") throw new Declined();
      }, () => (out.done?.status === "saved" ? { [key]: out.done.page.settings.values[key] } : set));
    } catch (error) {
      const own = fieldErrorOf(error, value, at.place.pluginName);
      return own === null ? { kind: "failed", error: messageOf(error) } : { kind: "refused", error: own };
    }
    if (out.done?.status === "saved") opts.answered(at.place, out.done.page, out.done.granted);
    return { kind: "saved" };
  };

  const saves = createFieldSaves<Record<string, Draft>, PluginPlace, Values>({
    place: opts.place,
    samePlace: (a, b) => a.workspace === b.workspace && a.plugin === b.plugin,
    valuesOf: (p) => p.values,
    save: async (key, draft, at) => {
      const schema = at.place.schema[key];
      if (!schema) return { kind: "unchanged" };
      const parsed = parseDraft(fieldKindOf(schema), schema, draft);
      if (!parsed.ok) return { kind: "invalid", error: parsed.error };
      if (sameValue(parsed.value, at.values[key])) return { kind: "unchanged" };
      const { workspace, plugin } = at.place;
      return sendPage(at, key, { [key]: parsed.value }, parsed.value, () =>
        saveSetting(schema, (grant) => savePluginSetting(workspace, plugin, key, parsed.value, grant), (ask) => {
          // The answer came after the page moved on: a dialog now would name another workspace.
          if (!at.live()) return Promise.reject(new PageMoved());
          return opts.confirmGrant(ask, at.place);
        }));
    },
    lost: (key, error, place) => {
      const field = place.schema[key]?.title ?? key;
      lostToast(`${place.workspace}:${place.plugin}:${key}`, sst("lostPlugin", { field, plugin: place.pluginName, workspace: place.workspaceName, reason: error }), error);
    },
    onPlace: opts.onPlace,
  });

  /** Reset to default and Approve: at once, as the field's newest commit, their answer the new page. */
  const act = (key: string, call: (workspace: string, plugin: string) => Promise<SettingsPage>, value?: unknown) => {
    saves.act(key, (at) => sendPage(at, key, value === undefined ? {} : { [key]: value }, value, async () =>
      ({ status: "saved", page: await call(at.place.workspace, at.place.plugin), granted: false })));
  };

  return {
    ...saves,
    reset: (key: string) => { act(key, (w, p) => resetPluginSetting(w, p, key)); },
    approve: (key: string, value: unknown) => { act(key, (w, p) => approvePluginSetting(w, p, key, value), value); },
  };
}

export type PluginSaves = ReturnType<typeof createPluginSaves>;
