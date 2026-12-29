// A plugin's settings page, `/settings/plugins/<id>?ws=<ws>` (wiki: Plugin manifest, "The form";
// rows 117–119 and 159 of MVP scope). Drawn from the manifest's `settings` as `plugin.settings`
// serves them; the values follow the plugins topic (`settings` of the plugin's view), so a hand
// edit or a `git pull` shows at once. The person edits drafts; Save sends one `plugin.settings.set`
// per changed setting, and the core's refusal shows on that field. Reset to default and Approve
// act at once. A folder of this computer (`pathScope: "absolute"`, kept in Papote, not the file) stays
// editable when the file cannot be written, and its Save asks for the grant it needs
// (state/folderSetting.ts, FolderGrantDialog). The title's picker (WorkspaceScope) shows the same plugin's settings in another
// workspace, only `?ws=` changed; its head (PluginPageHead) has the plugin's tile, description,
// Open and Remove…. The rows follow the manifest's order (the answer's `order`). Below the form,
// for a plugin added here: What it lends, What it may touch (`#plugin-grants`, where a refusal
// card links; a secret by its title), Who uses it and See its log (PluginLends, PluginGrants,
// PluginUsers). Not drawn yet: "Switch parts on and off", revoking one grant and "Extension
// slots" (no backend).

import type { SettingsPage } from "@bindings/SettingsPage";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf } from "../../state/client";
import { isMachineFolder, saveSetting, settingsRefusalOf, type FolderGrantAsk } from "../../state/folderSetting";
import { pluginBrowser } from "../../state/fs";
import { usePluginDetails } from "../../state/pluginDetails";
import { approvePluginSetting, loadPluginSettings, resetPluginSetting, savePluginSetting, usePlugins } from "../../state/plugins";
import { draftOf, fieldKindOf, parseDraft, rowOrder, sameValue, type Draft } from "../../state/pluginSettings";
import { followLink, storeHref } from "../../state/router";
import { Button, Glyph } from "../lib";
import { LOADING_LINE, NOTICE, NOTICE_BAD } from "../look";
import { InvestigateError } from "../InvestigateButton";
import { Advanced } from "./Advanced";
import { FolderGrantDialog } from "./FolderGrantDialog";
import { CARD, NOTE_LINE, SETTINGS_MAIN, WS_ACTIONS } from "./look";
import { settingsCount, st } from "./pluginSettingsStrings";
import { PluginGrants } from "./PluginGrants";
import { PluginLends, PluginLog } from "./PluginLends";
import { PluginPageHead } from "./PluginPageHead";
import { PluginUsers } from "./PluginUsers";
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
  const [drafts, setDrafts] = createStore<Record<string, Draft | undefined>>({});
  const [errors, setErrors] = createStore<Record<string, string | undefined>>({});
  const [saving, setSaving] = createSignal(false);
  const [said, setSaid] = createSignal<string | null>(null);
  const [formError, setFormError] = createSignal<string | null>(null);
  /** The grant a machine folder's save waits on (FolderGrantDialog), and what answers it. */
  const [grantAsk, setGrantAsk] = createSignal<{ ask: FolderGrantAsk; answer: (yes: boolean) => void } | null>(null);
  /** Bumped after a grant, so What it may touch reads its lists again. */
  const [granted, setGranted] = createSignal(0);
  const confirmGrant = (ask: FolderGrantAsk) => new Promise<boolean>((answer) => { setGrantAsk({ ask, answer }); });
  const answerGrant = (yes: boolean) => {
    const waiting = grantAsk();
    setGrantAsk(null);
    waiting?.answer(yes);
  };
  onCleanup(() => { answerGrant(false); });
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
  // Another plugin or workspace: what was typed or said was about the previous one.
  createEffect(on([slug, () => props.plugin], () => {
    answerGrant(false);
    setDrafts(reconcile({}));
    setErrors(reconcile({}));
    setSaid(null);
    setFormError(null);
    fetchPage();
  }));

  const page = () => { const l = load(); return l.status === "ready" ? l.page : null; };
  /** The values as the topic has them now, else as the last answer said. */
  const settings = () => view()?.settings ?? page()?.settings ?? null;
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
  /** A field is off while a save runs, and while the file cannot be written unless it is kept in Papote. */
  const lockedFor = (key: string) => saving() || (readOnly() && !machine(key));
  const saveOff = () => saving() || (readOnly() && !keys().some(machine));

  /** Takes the page a call answered, unless the person moved on to another one meanwhile. */
  const answered = (mine: number, p: SettingsPage) => { if (mine === ticket) setLoad({ status: "ready", page: p }); };

  /** Parses each edited draft: the changes to send, and whether any field is refused (its error is set). */
  const collectChanges = (p: SettingsPage, now: NonNullable<SettingsPage["settings"]>) => {
    const changes: [string, unknown][] = [];
    let bad = false;
    for (const key of Object.keys(drafts)) {
      const schema = p.schema[key];
      const draft = drafts[key];
      if (!schema || draft === undefined) continue;
      const parsed = parseDraft(fieldKindOf(schema), schema, draft);
      if (!parsed.ok) {
        setErrors(key, parsed.error);
        bad = true;
      } else if (!sameValue(parsed.value, now.values[key])) changes.push([key, parsed.value]);
      else setDrafts(key, undefined);
    }
    return { changes, bad };
  };

  /** A refusal that is the field's own: a value the schema refuses, a machine folder whose item is blocked. */
  const fieldErrorOf = (error: unknown, value: unknown): string | null => {
    if (error instanceof RpcFailure && error.code === codes.invalidParams) return error.message;
    if (settingsRefusalOf(error)?.reason === "blocked") return st("field.blocked", { folder: String(value), plugin: name() });
    return null;
  };

  /** A refusal of the field is shown on it; anything else is the form's. True when it stops the save. */
  const showSaveError = (key: string, error: unknown, value: unknown): boolean => {
    const own = fieldErrorOf(error, value);
    if (own !== null) {
      setErrors(key, own);
      return false;
    }
    setFormError(messageOf(error));
    return true;
  };

  /** A saved field: shows the page the call answered, counts a grant, clears the field's draft and error. */
  const settled = (key: string, done: { page: SettingsPage; granted?: boolean }, mine: number) => {
    answered(mine, done.page);
    if (done.granted) setGranted((n) => n + 1);
    setDrafts(key, undefined);
    setErrors(key, undefined);
  };

  /** Sends the changes one by one; true when a field was refused or the save stopped on an error. */
  const sendChanges = async (changes: [string, unknown][], mine: number): Promise<boolean> => {
    const [s, plugin] = [slug(), props.plugin];
    let failed = false;
    for (const [key, value] of changes) {
      const schema = page()?.schema[key];
      if (!schema) continue;
      try {
        const done = await saveSetting(schema, (grant) => savePluginSetting(s, plugin, key, value, grant), confirmGrant);
        if (mine !== ticket) break;
        if (done.status === "declined") {
          failed = true;
          setErrors(key, st("grant.declined"));
          continue;
        }
        settled(key, done, mine);
      } catch (error) {
        if (mine !== ticket) break;
        failed = true;
        if (showSaveError(key, error, value)) break;
      }
    }
    return failed;
  };

  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    const p = page();
    const now = settings();
    if (saving() || !p || !now) return;
    setSaid(null);
    setFormError(null);
    const { changes, bad } = collectChanges(p, now);
    if (bad) {
      setSaid(st("page.fix"));
      return;
    }
    if (changes.length === 0) {
      setSaid(st("page.unchanged"));
      return;
    }
    setSaving(true);
    const mine = ticket;
    const failed = await sendChanges(changes, mine);
    setSaving(false);
    if (mine === ticket) setSaid(failed ? st("page.fix") : st("page.saved"));
  };

  /** Reset to default and Approve: at once, their answer the new page. */
  const act = async (key: string, call: (workspace: string, plugin: string) => Promise<SettingsPage>) => {
    const mine = ticket;
    setSaid(null);
    setFormError(null);
    try {
      answered(mine, await call(slug(), props.plugin));
      if (mine !== ticket) return;
      setDrafts(key, undefined);
      setErrors(key, undefined);
    } catch (error) {
      if (mine === ticket) setFormError(messageOf(error));
    }
  };

  const row = (key: string) => (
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
          draft={drafts[key] ?? draftOf(fieldKindOf(schema()), settings()?.values[key])}
          overridden={settings()?.overridden.includes(key) ?? false}
          issue={settings()?.issues.find((i) => i.key === key && i.kind !== "unknown")}
          error={errors[key]}
          disabled={lockedFor(key)}
          file={settings()?.file ?? ""}
          browse={{ browser: browser(), folder: ws().folder ?? null }}
          onDraft={(d) => { setDrafts(key, d); setErrors(key, undefined); setSaid(null); }}
          onReset={() => void act(key, (w, p) => resetPluginSetting(w, p, key))}
          onApprove={(value) => void act(key, (w, p) => approvePluginSetting(w, p, key, value))}
        />
        </Show>
      )}
    </Show>
  );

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
            <form class="flex flex-col gap-4" id="plugin-settings" aria-labelledby="ps-h" novalidate onSubmit={(e) => void save(e)}>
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
              <Advanced hint={settingsCount(advanced().length)} id="plugin-advanced">
                <Show when={advanced().length > 0}>
                  <div><For each={advanced()}>{(key) => row(key)}</For></div>
                </Show>
              </Advanced>
              <div class={WS_ACTIONS}>
                <Button type="submit" tone="primary" size="large" disabled={saveOff()} data-action="save-plugin-settings">
                  {saving() ? st("page.saving") : st("page.save")}
                </Button>
                <Show when={formError()}>{(m) => <><p class="text-xs text-bad-text" role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Plugin settings: save" message={m()} plugin={props.plugin} /></>}</Show>
                <output class="block text-xs text-muted">{said() ?? ""}</output>
              </div>
            </form>
          )}
        </Match>
      </Switch>
      <FolderGrantDialog ask={grantAsk()?.ask ?? null} plugin={name()} workspace={ws().name} onAnswer={answerGrant} />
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
