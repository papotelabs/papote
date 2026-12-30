// After a Reload: what the new manifests ask for beyond the grants, per plugin and workspace,
// drawn as the add-plugin card draws a grant (GrantList), each with its own Grant button that
// sends `plugin.grantNew` with exactly what is shown (wiki: Plugin runtime › As built: Reload).
// A reload never widens a grant: until the person grants here, the plugin runs with its old one.
//
// `-32002` `changed` (the manifest moved again) says so and offers to reload that plugin again,
// whose new answer replaces its entries. Mounted when there is something to ask; `onClose` runs
// once it closes (Done, Not now, Escape), with what it did not grant.

import { For, Match, Show, Switch, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createStore, produce, unwrap } from "solid-js/store";
import { workspaces } from "../../state/client";
import { grantNewPermissions, reloadPlugin } from "../../state/plugins";
import { defaultDeclined, toggled } from "../../state/requests";
import { grantFailureOf, grantKey, reloadErrorText, replaceGrants, type GrantFailure, type NewGrant } from "../../state/pluginReload";
import { rl } from "../../state/pluginReloadStrings";
import { heldBackText } from "../../state/installStrings";
import { GrantList } from "../plugins/GrantList";
import { Button, Dialog, DialogFooter } from "../lib";
import { BADGE_NON } from "./look";
import { PLUG_PLAN } from "./marketLook";

/** Where one entry stands: waiting, being granted, granted, or why it was not. */
type EntryState = { kind: "open" } | { kind: "busy" } | { kind: "granted" } | { kind: "failed"; failure: GrantFailure };

/** A plugin reloaded again from here, and what came of it (the entries said nothing new, or it failed). */
interface Reloaded {
  busy: boolean;
  error: string | null;
  /** Its new answer asked for nothing new anywhere: its entries are gone, and this says why. */
  nothingNew: boolean;
  /** Where its new answer says it does not run now (`heldBack`), as a sentence; "" when it runs everywhere. */
  held: string;
}

export function GrantNewDialog(props: { grants: readonly NewGrant[]; nameOf: (id: string) => string; onClose: (left: NewGrant[]) => void }) {
  // The grants are fixed when it opens; a reload again from here changes them in its own store.
  const [state, setState] = createStore<{
    grants: NewGrant[];
    entries: Record<string, EntryState>;
    reloaded: Record<string, Reloaded>;
    /** The new items the person unticked, by grant: the optional ones until they choose. */
    declined: Record<string, string[]>;
  }>({
    grants: [...untrack(() => props.grants)],
    entries: {},
    reloaded: {},
    declined: {},
  });
  const declinedOf = (g: NewGrant): readonly string[] => state.declined[grantKey(g)] ?? defaultDeclined(g.requests);
  const toggle = (g: NewGrant) => (item: string, ticked: boolean) => {
    setState("declined", grantKey(g), toggled(declinedOf(g), item, ticked));
  };
  const entryOf = (g: NewGrant): EntryState => state.entries[grantKey(g)] ?? { kind: "open" };
  const wsName = (slug: string) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;
  const allSettled = () => state.grants.every((g) => entryOf(g).kind === "granted");

  const grant = async (g: NewGrant) => {
    const key = grantKey(g);
    if (entryOf(g).kind === "busy") return;
    setState("entries", key, { kind: "busy" });
    try {
      await grantNewPermissions(g.workspace, g.plugin, g.permissions, declinedOf(g));
      setState("entries", key, { kind: "granted" });
    } catch (error: unknown) {
      setState("entries", key, { kind: "failed", failure: grantFailureOf(error, props.nameOf(g.plugin), wsName(g.workspace)) });
    }
  };

  const reloadAgain = async (plugin: string) => {
    if (state.reloaded[plugin]?.busy === true) return;
    setState("reloaded", plugin, { busy: true, error: null, nothingNew: false, held: "" });
    try {
      const result = await reloadPlugin(plugin);
      setState(produce((s) => {
        s.grants = replaceGrants(s.grants, result);
        // Its entries start over: what is shown now is the new answer.
        for (const key of Object.keys(s.entries)) if (key.startsWith(`${plugin}\n`)) s.entries[key] = { kind: "open" };
        s.declined = Object.fromEntries(Object.entries(s.declined).filter(([key]) => !key.startsWith(`${plugin}\n`)));
        s.reloaded[plugin] = { busy: false, error: null, nothingNew: result.ungranted.length === 0, held: heldBackText(result.heldBack, wsName, [props.nameOf(plugin)]) };
      }));
    } catch (error: unknown) {
      setState("reloaded", plugin, { busy: false, error: reloadErrorText(error, props.nameOf(plugin)), nothingNew: false, held: "" });
    }
  };

  const close = () => { props.onClose(unwrap(state.grants).filter((g) => entryOf(g).kind !== "granted")); };

  return (
    <Dialog open title={rl("dlg.title")} size="wide" aria-describedby="gn-d" data-dialog="plugin-grant-new" onClose={close}>
      <p id="gn-d" class="text-sm">{rl("dlg.lede")}</p>
      <Show when={state.grants.length > 0} fallback={<output class="block text-sm" data-grants-none="true">{rl("row.noPlugin")}</output>}>
        <ul class={PLUG_PLAN} aria-label={rl("dlg.title")}>
          <For each={state.grants}>
            {(g) => {
              const name = () => props.nameOf(g.plugin);
              const workspace = () => wsName(g.workspace);
              const entry = () => entryOf(g);
              return (
                <li class="flex flex-col gap-2" data-grant-new={grantKey(g)} data-plugin={g.plugin} data-workspace={g.workspace}>
                  <GrantList
                    plugin={g.plugin}
                    name={name()}
                    permissions={g.permissions}
                    workspace={g.workspace}
                    requests={g.requests}
                    declined={declinedOf(g)}
                    onToggle={toggle(g)}
                    title={<>{name()} <span class={BADGE_NON}>{g.version}</span> <span class="text-xs text-muted">{rl("dlg.in", { workspace: workspace() })}</span></>}
                  />
                  <div class="flex flex-wrap items-center gap-2">
                    <Switch>
                      <Match when={entry().kind === "granted"}>
                        <output class="text-xs" data-granted="true">{rl("dlg.granted", { workspace: workspace() })}</output>
                      </Match>
                      <Match when={(() => { const e = entry(); return e.kind === "failed" ? e.failure : null; })()}>
                        {(failure) => (
                          <>
                            <span class="text-xs text-bad-text" role="alert" data-grant-error={failure().kind}>{failure().text}</span>
                            <InvestigateError surface="settings" area="New permissions dialog" message={failure().text} plugin={g.plugin} details={{ Workspace: g.workspace, Failure: failure().kind }} />
                            <Show
                              when={failure().kind === "changed"}
                              fallback={<Button data-action="grant-new" onPress={() => void grant(g)}>{rl("dlg.grant", { workspace: workspace() })}</Button>}
                            >
                              <Button
                                data-action="reload-again"
                                disabled={state.reloaded[g.plugin]?.busy === true}
                                onPress={() => void reloadAgain(g.plugin)}
                              >
                                {state.reloaded[g.plugin]?.busy === true ? rl("row.reloading") : rl("dlg.reloadAgain", { plugin: name() })}
                              </Button>
                            </Show>
                          </>
                        )}
                      </Match>
                      <Match when={true}>
                        <Button tone="primary" data-action="grant-new" disabled={entry().kind === "busy"} onPress={() => void grant(g)}>
                          {entry().kind === "busy" ? rl("dlg.granting") : rl("dlg.grant", { workspace: workspace() })}
                        </Button>
                      </Match>
                    </Switch>
                  </div>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
      <For each={Object.entries(state.reloaded)}>
        {([plugin, r]) => (
          <>
            <Show when={r.error}>
              {(m) => <><p class="text-xs text-bad-text" role="alert" data-reload-error={plugin}>{m()}</p><InvestigateError surface="settings" area="New permissions dialog: reload" message={m()} plugin={plugin} /></>}
            </Show>
            <Show when={r.nothingNew}>
              <output class="block text-xs" data-nothing-new={plugin}>{rl("dlg.nothingNew", { plugin: props.nameOf(plugin) })}</output>
            </Show>
            <Show when={r.held}>
              {(held) => <output class="block text-xs" data-held-back={plugin}>{held()}</output>}
            </Show>
          </>
        )}
      </For>
      <DialogFooter>
        <Button size="large" emphasis={allSettled() ? undefined : "low"} tone={allSettled() ? "primary" : undefined} data-action="close-grant-new" onPress={close}>
          {allSettled() ? rl("dlg.done") : rl("dlg.notNow")}
        </Button>
      </DialogFooter>
    </Dialog>
  );
}
