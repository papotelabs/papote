// "What it may touch" on a plugin's settings page (mockup generic/plugin-settings.html; wiki:
// Permissions and approval levels › 8, A plugin's page; Plugin sandbox › Grants and recorded paths):
// the plugin's two lists in this workspace, **Granted** (each item with its size, where it came from
// and, for a program, where it runs from, and **Block** and **Remove**) and **Blocked** (each with
// **Unblock**), read with `plugin.permissions` and changed with `plugin.changePermissions`. They
// include every **Always allow** and every item an approval level added since the manifest's asks.
//
// Reached from a refusal card at `#plugin-grants` (pluginGrantsHref), one program of it at
// `#grant-program-<name>`: Settings brings it into view and rings it (state/settingsAnchor.ts).
// The page's grant (the plugins topic) changes when a list does, here or elsewhere: the lists are
// read again then.

import type { ItemsChange } from "@bindings/ItemsChange";
import type { PermissionsView } from "@bindings/PermissionsView";
import type { PluginGrant } from "@bindings/PluginGrant";
import { Match, Show, Switch, createEffect, createSignal, on, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection } from "../../state/client";
import { loadLevels } from "../../state/levels";
import { ANYTHING_ELSE } from "../../state/permissionWords";
import { GRANTS_ANCHOR, secretTitleOf } from "../../state/pluginPage";
import { revokeErrorText } from "../../state/pluginRevoke";
import { SANDBOX_LINE } from "../../state/sandboxLines";
import { Button, Glyph } from "../lib";
import { LOADING_LINE } from "../look";
import { SANDBOX_NOTE } from "../plugins/grantLook";
import { NoSandboxNote } from "../plugins/NoSandboxNote";
import { CARD } from "./look";
import { GrantsDetect } from "./GrantsDetect";
import { PermissionLists } from "./PermissionLists";
import { PP_NOTE } from "./pluginPageLook";
import { ps } from "./permissionStrings";
import { st } from "./pluginSettingsStrings";

type Load = { status: "loading" } | { status: "ready"; view: PermissionsView } | { status: "error"; message: string };

/** The sentence that says what a change did to `item`. */
function changeDone(c: ItemsChange, item: string): string {
  if (c.unblock !== undefined) return ps("grants.unblocked", { item });
  if (c.block !== undefined) return ps("grants.blocked", { item });
  if (c.grant !== undefined) return ps("grants.regranted", { item });
  return st("touch.revoked", { entry: item });
}

export function PluginGrants(props: {
  plugin: string;
  name: string;
  grant: PluginGrant;
  workspace: string;
  workspaceName: string;
  /** Changed by the page after it granted something (a machine folder setting): the lists are read again. */
  refresh?: number;
  /** The title of each of its secrets, by id: a secret item is shown by it, the item as written under it. */
  secretTitles?: Readonly<Record<string, string>>;
}) {
  const titleOf = (item: string) => secretTitleOf(item, props.plugin, props.secretTitles ?? {});
  const [load, setLoad] = createSignal<Load>({ status: "loading" });
  const [busy, setBusy] = createSignal(false);
  const [failure, setFailure] = createSignal<string | null>(null);
  const [said, setSaid] = createSignal<string | null>(null);
  let asked = 0;

  const read = () => {
    const mine = ++asked;
    connection.request("plugin.permissions", { workspace: props.workspace, plugin: props.plugin }).then(
      (view) => { if (mine === asked) setLoad({ status: "ready", view }); },
      (error: unknown) => {
        if (mine === asked) setLoad({ status: "error", message: revokeErrorText(error, props.name, props.workspaceName) });
      },
    );
  };
  // Read when shown, and again when the grant on the topic changes (a card, a request, another window).
  const key = () => JSON.stringify([props.grant.items, props.grant.permissions]);
  createEffect(on([() => props.workspace, () => props.plugin, key, () => props.refresh], () => { read(); }));
  // The origin line names the level that added an item.
  createEffect(on(() => props.workspace, (ws) => { void loadLevels(ws); }));
  onCleanup(() => { asked += 1; });

  const change = (c: ItemsChange) => {
    if (busy()) return;
    setBusy(true);
    setFailure(null);
    setSaid(null);
    const mine = ++asked;
    connection.request("plugin.changePermissions", { workspace: props.workspace, plugin: props.plugin, change: c }).then(
      (result) => {
        if (mine === asked) setLoad({ status: "ready", view: result.permissions });
        const item = c.remove?.[0] ?? c.block?.[0] ?? c.unblock?.[0] ?? c.grant?.[0] ?? "";
        const done = changeDone(c, item);
        setSaid(result.restarted ? ps("grants.doneRestarted", { done, restarted: st("touch.restarted", { plugin: props.name }) }) : done);
      },
      (error: unknown) => {
        setFailure(revokeErrorText(error, props.name, props.workspaceName));
        read();
      },
    ).finally(() => { setBusy(false); });
  };

  const empty = () => st("touch.noneYet", { plugin: props.name });
  /** Detect again is offered while the plugin holds a granted program. */
  const hasPrograms = () => {
    const l = load();
    return l.status === "ready" && l.view.granted.some((r) => r.item.startsWith("program:"));
  };

  return (
    <section class={CARD} id={GRANTS_ANCHOR} aria-labelledby="pp-touch-h" data-part="grants">
      <h2 id="pp-touch-h">{st("touch.h")}</h2>
      <p class={PP_NOTE}>{st("touch.lede", { workspace: props.workspaceName })}</p>
      <NoSandboxNote backend={props.grant.backend} />
      <Show when={props.grant.backend === "wasm"}>
        <p class={SANDBOX_NOTE} data-sandbox="wasm"><Glyph name="lock" /> <em>{SANDBOX_LINE}</em></p>
      </Show>
      <Switch>
        <Match when={load().status === "loading"}>
          <output class={LOADING_LINE}>{st("touch.loading")}</output>
        </Match>
        {/* keyed: a new answer (after a change) draws its lists again, not the first one's */}
        <Match when={load()} keyed>
          {(state) => {
            if (state.status === "error") {
              return (
                <div class="flex flex-wrap items-center gap-2">
                  <p class="m-0 text-xs text-bad-text" role="alert" data-grants-error="">{state.message}</p>
                  <Button data-action="grants-retry" onPress={() => { read(); }}>{st("touch.retry")}</Button>
                  <InvestigateError surface="settings" area="Plugin settings: permissions" message={state.message} plugin={props.plugin} />
                </div>
              );
            }
            if (state.status !== "ready") return null;
            return <PermissionLists view={state.view} busy={busy()} none={empty()} onChange={change} titleOf={titleOf} />;
          }}
        </Match>
      </Switch>
      <Show when={hasPrograms()}>
        <GrantsDetect workspace={props.workspace} plugin={props.plugin} onDetected={read} />
      </Show>
      <Show when={failure()}>
        {(m) => <><p class="m-0 text-xs text-bad-text" role="alert" data-revoke-error="">{m()}</p><InvestigateError surface="settings" area="Plugin settings: permissions" message={m()} plugin={props.plugin} /></>}
      </Show>
      <output class={`block ${PP_NOTE}`} data-revoked="">{said() ?? ""}</output>
      <p class={PP_NOTE} data-part="anything-else">{ANYTHING_ELSE}</p>
    </section>
  );
}
