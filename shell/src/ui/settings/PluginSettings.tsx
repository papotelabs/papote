// A plugin's settings page, `/settings/plugins/<id>?ws=<ws>` (wiki: Plugin manifest, "The form";
// rows 117–119 and 159 of MVP scope). Drawn from the manifest's `settings` as `plugin.settings`
// serves them; the values follow the plugins topic (`settings` of the plugin's view), so a hand
// edit or a `git pull` shows at once. Every setting saves at once, on its own (pluginSettingSaves.ts:
// one `plugin.settings.set` each): a switch, a choice, a pick or a list's entry as soon as it
// changes; typed text when the field is left or on Enter, Escape putting the value in use back. The
// core's refusal shows on that field, what was typed kept; Saving… and Saved. show under the form.
// Reset to default and Approve act at once. A folder of this computer (`pathScope: "absolute"`,
// kept in Papote, not the file) stays editable when the file cannot be written, and its save asks
// for the grant it needs (state/folderSetting.ts, FolderGrantDialog). The title's picker
// (WorkspaceScope) shows the same plugin's settings in another workspace, only `?ws=` changed:
// what was typed and not yet saved goes to the workspace it was typed for first. Its head
// (PluginPageHead) has the plugin's tile, description, Open and Remove…. The rows follow the
// manifest's order (the answer's `order`). Below the form, for a plugin added here: What it lends,
// What it may touch (`#plugin-grants`, where a refusal card links; a secret by its title), Who uses
// it and See its log (PluginLends, PluginGrants, PluginUsers). Not drawn yet: "Switch parts on and
// off", revoking one grant and "Extension slots" (no backend).

import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import { messageOf } from "../../state/client";
import { isMachineFolder, type FolderGrantAsk } from "../../state/folderSetting";
import { pluginBrowser } from "../../state/fs";
import { usePluginDetails } from "../../state/pluginDetails";
import { loadPluginSettings, usePlugins } from "../../state/plugins";
import { draftOf, fieldKindOf, rowOrder } from "../../state/pluginSettings";
import { followLink, storeHref } from "../../state/router";
import { Button, Glyph } from "../lib";
import { LOADING_LINE, NOTICE, NOTICE_BAD } from "../look";
import { InvestigateError } from "../InvestigateButton";
import { Advanced } from "./Advanced";
import { FolderGrantDialog } from "./FolderGrantDialog";
import { CARD, NOTE_LINE, SETTINGS_MAIN } from "./look";
import { createPluginSaves, type PluginPlace } from "./pluginSettingSaves";
import { settingsCount, st } from "./pluginSettingsStrings";
import { PluginGrants } from "./PluginGrants";
import { PluginLends, PluginLog } from "./PluginLends";
import { PluginPageHead } from "./PluginPageHead";
import { PluginUsers } from "./PluginUsers";
import { SaveStatus } from "./SaveStatus";
import { SecretSetting } from "./SecretSetting";
import { SettingRow } from "./SettingRow";

type Load = { status: "loading" } | { status: "ready"; page: SettingsPage } | { status: "error"; message: string };

export function PluginSettingsPage(props: { plugin: string; snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  const slug = () => ws().slug;
  const plugins = usePlugins(slug);
  const view = () => plugins().data?.plugins[props.plugin];
  const name = () => view()?.name ?? props.plugin;
  /** Another plugin's name, or null when this Papote does not know it. */
  const knownName = (id: string) => { const d = plugins().data; return d && Object.hasOwn(d.plugins, id) ? (d.plugins[id]?.name ?? null) : null; };
  const [load, setLoad] = createSignal<Load>({ status: "loading" });
  const details = usePluginDetails(() => props.plugin, slug);
  /** The grant a machine folder's save waits on (FolderGrantDialog), and what answers it. */
  const [grantAsk, setGrantAsk] = createSignal<{ ask: FolderGrantAsk; place: PluginPlace; answer: (yes: boolean) => void } | null>(null);
  /** Bumped after a grant, so What it may touch reads its lists again. */
  const [granted, setGranted] = createSignal(0);
  /** The dialog names the workspace and plugin the save is for, whatever the page shows by then. */
  const confirmGrant = (ask: FolderGrantAsk, place: PluginPlace) => new Promise<boolean>((answer) => { setGrantAsk({ ask, place, answer }); });
  const answerGrant = (yes: boolean) => {
    const waiting = grantAsk();
    setGrantAsk(null);
    waiting?.answer(yes);
  };
  let ticket = 0;

  const fetchPage = () => {
    ticket += 1;
    const mine = ticket;
    setLoad({ status: "loading" });
    loadPluginSettings(slug(), props.plugin).then(
      (page) => { if (mine === ticket) setLoad({ status: "ready", page }); },
      (error: unknown) => { if (mine === ticket) setLoad({ status: "error", message: messageOf(error) }); },
    );
  };

  const page = () => { const l = load(); return l.status === "ready" ? l.page : null; };
  /** The values as the topic has them now, else as the last answer said. */
  const settings = () => view()?.settings ?? page()?.settings ?? null;

  const saves = createPluginSaves({
    place: () => ({
      workspace: slug(),
      workspaceName: ws().name,
      plugin: props.plugin,
      pluginName: name(),
      schema: page()?.schema ?? {},
      values: { ...(settings()?.values ?? {}) },
    }),
    confirmGrant,
    // The page a save answered, unless the person moved on to another workspace meanwhile.
    answered: (place, p, grant) => {
      if (place.workspace !== slug()) return;
      setLoad({ status: "ready", page: p });
      if (grant) setGranted((n) => n + 1);
    },
    // Another workspace: what was typed went to the previous one; a grant asked for it is declined.
    onPlace: () => {
      answerGrant(false);
      fetchPage();
    },
  });
  // eslint-disable-next-line solid/reactivity -- the first page, once; another place fetches again in onPlace
  fetchPage();
  onCleanup(() => { answerGrant(false); });
  /** The values the rows show: the topic's, with what a save sends or the server took laid over. */
  const shown = createMemo(() => saves.values());

  // In the manifest's order (the answer's `order`), not the schema object's.
  const keys = createMemo(() => { const p = page(); return p === null ? [] : rowOrder(p.order, p.schema); });
  /** The words a person knows each secret by, by id: its setting's title, else its label in `permissions.secrets`. */
  const secretTitles = createMemo(() => {
    const titles: Record<string, string> = {};
    for (const [key, s] of Object.entries(page()?.schema ?? {})) if (s.type === "secret" && s.title) titles[key] = s.title;
    for (const s of view()?.added?.permissions.secrets ?? []) if (s.label.trim() !== "") titles[s.id] ??= s.label;
    return titles;
  });
  const plain = () => keys().filter((k) => page()?.schema[k]?.advanced !== true);
  const advanced = () => keys().filter((k) => page()?.schema[k]?.advanced === true);
  const unknown = () => (settings()?.issues ?? []).filter((i) => i.kind === "unknown");
  const browser = createMemo(() => pluginBrowser(slug(), props.plugin));
  const readOnly = () => (settings()?.readOnly ?? null) !== null;
  const machine = (key: string) => { const schema = page()?.schema[key]; return schema !== undefined && isMachineFolder(schema); };
  /** A field is off while the file cannot be written, unless it is kept in Papote; never while a save runs. */
  const lockedFor = (key: string) => readOnly() && !machine(key);

  const row = (key: string) => {
    // The places the row was drawn for: a path checked after the page moved on is saved there.
    const born = untrack(saves.epoch);
    return (
      <Show when={page()?.schema[key]}>
        {(schema) => (
          <Show
            when={fieldKindOf(schema()) !== "secret"}
            fallback={
              <SecretSetting
                workspace={slug()}
                plugin={props.plugin}
                pluginName={name()}
                setting={key}
                title={schema().title ?? key}
                description={schema().description}
                workspaceName={ws().name}
              />
            }
          >
            <SettingRow
              setting={key}
              schema={schema()}
              draft={saves.draft(key) ?? draftOf(fieldKindOf(schema()), shown()[key])}
              inUse={draftOf(fieldKindOf(schema()), shown()[key])}
              overridden={settings()?.overridden.includes(key) ?? false}
              issue={settings()?.issues.find((i) => i.key === key && i.kind !== "unknown")}
              error={saves.error(key)}
              disabled={lockedFor(key)}
              file={settings()?.file ?? ""}
              browse={{ browser: browser(), folder: ws().folder ?? null }}
              onEdit={(d) => { saves.edit(key, d); }}
              onCommit={() => { saves.commit(key); }}
              onRevert={() => saves.revert(key)}
              onSet={(d) => { saves.set(key, d, born); }}
              onType={(text) => { saves.note(key, text); }}
              onReset={() => { saves.reset(key); }}
              onApprove={(value) => { saves.approve(key, value); }}
              saved={saves.statusOf(key)}
            />
          </Show>
        )}
      </Show>
    );
  };

  const store = () => storeHref(props.plugin, slug());

  return (
    <div class={SETTINGS_MAIN} data-plugin-settings={props.plugin}>
      <PluginPageHead plugin={props.plugin} snapshot={props.snapshot} view={view() ?? undefined} name={name()} />
      <Switch>
        <Match when={view()?.added === null}>
          <output class={`block ${NOTICE}`} data-view-error="plugin-not-added">
            {st("page.notAdded", { plugin: name(), workspace: ws().name })}{" "}
            <a href={store()} onClick={(e) => { followLink(e, store()); }}>{st("page.storePage")}</a>
          </output>
        </Match>
        <Match when={load().status === "loading"}>
          <output class={LOADING_LINE}>{st("page.loading", { plugin: name() })}</output>
        </Match>
        <Match when={(() => { const l = load(); return l.status === "error" ? l : null; })()}>
          {(l) => (
            <div class={NOTICE_BAD} role="alert" data-view-error="plugin-settings">
              {st("page.failed", { plugin: name(), message: l().message })}{" "}
              <Button data-action="retry-plugin-settings" onPress={fetchPage}>{st("page.retry")}</Button>
              <InvestigateError surface="settings" area="Plugin settings" message={st("page.failed", { plugin: name(), message: l().message })} plugin={props.plugin} />
            </div>
          )}
        </Match>
        <Match when={keys().length === 0}>
          <output class="block text-sm text-muted">{st("page.none", { plugin: name() })}</output>
        </Match>
        <Match when={settings()}>
          {(s) => (
            <form class="flex flex-col gap-4" id="plugin-settings" aria-labelledby="ps-h" novalidate onSubmit={(e) => { e.preventDefault(); }}>
              <Show when={s().fileError}>
                {(reason) => <><div class={NOTICE_BAD} role="alert" data-file-error="">{st("page.fileError", { file: s().file, reason: reason() })}</div><InvestigateError surface="settings" area="Plugin settings" message={st("page.fileError", { file: s().file, reason: reason() })} plugin={props.plugin} /></>}
              </Show>
              <Show when={s().readOnly}>
                {(r) => <output class={`block ${NOTICE}`} data-read-only={r()}>{st(r() === "noFolder" ? "page.noFolder" : "page.folderGone")}</output>}
              </Show>
              <section class={CARD} aria-labelledby="ps-h">
                <h2 id="ps-h">{st("page.settings")}</h2>
                <div>
                  <For each={plain()}>{(key) => row(key)}</For>
                </div>
                <For each={unknown()}>{(i) => <p class="m-0 text-xs text-muted" data-issue="unknown">{st("field.unknown", { key: i.key })}</p>}</For>
                <p class={NOTE_LINE}><Glyph name="file-text" /> {st("page.file", { file: s().file })}</p>
              </section>
              <Advanced hint={settingsCount(advanced().length)} id="plugin-advanced" keep={`plugin/${props.plugin}`}>
                <Show when={advanced().length > 0}>
                  <div><For each={advanced()}>{(key) => row(key)}</For></div>
                </Show>
              </Advanced>
              <SaveStatus status={saves.status()} failed={saves.failed()} area="Plugin settings: save" plugin={props.plugin} data-save-status="plugin-settings" pinned />
            </form>
          )}
        </Match>
      </Switch>
      <FolderGrantDialog ask={grantAsk()?.ask ?? null} plugin={grantAsk()?.place.pluginName ?? name()} workspace={grantAsk()?.place.workspaceName ?? ws().name} onAnswer={answerGrant} />
      <Show when={view()?.added}>
        {(grant) => (
          <>
            <PluginLends details={details.state()} name={name()} workspaceName={ws().name} nameOf={knownName} onRetry={details.retry} />
            <PluginGrants plugin={props.plugin} name={name()} grant={grant()} workspace={slug()} workspaceName={ws().name} refresh={granted()} secretTitles={secretTitles()} />
            <PluginUsers plugin={props.plugin} name={name()} workspace={slug()} workspaceName={ws().name} requiredBy={view()?.requiredBy ?? []} />
            <PluginLog plugin={props.plugin} name={name()} workspace={slug()} workspaceName={ws().name} />
          </>
        )}
      </Show>
    </div>
  );
}
