// "What it may touch" on a plugin's settings page (mockup generic/plugin-settings.html; wiki:
// Plugin sandbox › Grants and recorded paths): the grant recorded when the plugin was added to
// this workspace (`PluginView.added`), with every **Always allow** since, so not the manifest's
// asks. Each program says where it was found; the core's large-permission labels come from
// `plugin.details` (`programFlags`) when it has answered. The kinds it holds none of are chips.
//
// Each entry has a Revoke, confirmed in a dialog, which takes it out of the grant (`plugin.revoke`).
// Reached from a refusal card at `#plugin-grants` (pluginGrantsHref), one program of it at
// `#grant-program-<name>`: Settings brings it into view and rings it (state/settingsAnchor.ts).

import type { PluginGrant } from "@bindings/PluginGrant";
import type { ProgramFlag } from "@bindings/ProgramFlag";
import { For, Show, createMemo, createSignal } from "solid-js";
import { GRANTS_ANCHOR, untouched } from "../../state/pluginPage";
import { grantProgramAnchor } from "../../state/settingsAnchor";
import { hostValues, revokeErrorText, revokeGrant, revokePayload } from "../../state/pluginRevoke";
import { LARGE_WORDS, RUNS_AS_YOU, SANDBOX_LINE, flagFor, programNameOf } from "../../state/sandboxLines";
import { permissionRows } from "../../state/storePage";
import { Button, Dialog, Glyph, IconButton } from "../lib";
import { NMAIN, NMETA } from "../look";
import { PLABEL, PLABEL_BIG, PLABELS, SANDBOX_NOTE } from "../plugins/grantLook";
import { NoSandboxNote } from "../plugins/NoSandboxNote";
import { CARD } from "./look";
import { PP_ICON, PP_LIST, PP_NONE, PP_NONE_CHIP, PP_NOTE, PP_ROW } from "./pluginPageLook";
import { MP_VAL, MP_VALS } from "./storeLook";
import { st, type SettingsStringKey } from "./pluginSettingsStrings";

/** The entry a Revoke was pressed on: its row, the value to send, and the words shown for it. */
interface Asked {
  row: string;
  value: string;
  shown: string;
}

export function PluginGrants(props: {
  plugin: string;
  name: string;
  grant: PluginGrant;
  /** The core's labels of its programs; empty until `plugin.details` answers. */
  flags: readonly ProgramFlag[];
  workspace: string;
  workspaceName: string;
}) {
  const rows = createMemo(() => permissionRows(props.grant.permissions));
  const none = createMemo(() => untouched(props.grant.permissions));
  const [asked, setAsked] = createSignal<Asked | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [failure, setFailure] = createSignal<string | null>(null);
  const [said, setSaid] = createSignal<string | null>(null);

  const program = (entry: string) => {
    const name = programNameOf(entry);
    const path = props.grant.programPaths[name];
    return {
      flag: flagFor(props.flags, entry),
      where: path === undefined ? st("touch.notFound") : st("touch.foundAt", { path }),
    };
  };

  const stops = (a: Asked) => {
    const kind = a.row.startsWith("secret:") ? "secret" : a.row;
    return st(`touch.stops.${kind}` as SettingsStringKey, { plugin: props.name, entry: a.shown });
  };
  // The host row shows words; what is sent is the capability at the same place in the grant.
  const ask = (row: string, shown: string, index: number) => {
    const value = row === "host" ? (hostValues(props.grant.permissions)[index] ?? shown) : shown;
    setFailure(null);
    setSaid(null);
    setAsked({ row, value, shown });
  };
  const close = () => {
    if (!busy()) setAsked(null);
  };
  const revoke = async () => {
    const a = asked();
    if (a === null || busy()) return;
    const payload = revokePayload({ key: a.row, value: a.value }, props.grant.permissions);
    if (payload === null) {
      setFailure(revokeErrorText(new Error("This entry cannot be revoked."), props.name, props.workspaceName));
      return;
    }
    setBusy(true);
    setFailure(null);
    try {
      const restarted = await revokeGrant(props.workspace, props.plugin, payload);
      const done = st("touch.revoked", { entry: a.shown });
      setSaid(restarted ? `${done} ${st("touch.restarted", { plugin: props.name })}` : done);
      setAsked(null);
    } catch (error) {
      setFailure(revokeErrorText(error, props.name, props.workspaceName));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section class={CARD} id={GRANTS_ANCHOR} aria-labelledby="pp-touch-h" data-part="grants">
      <h2 id="pp-touch-h">{st("touch.h")}</h2>
      <p class={PP_NOTE}>{st("touch.lede", { workspace: props.workspaceName })}</p>
      <NoSandboxNote backend={props.grant.backend} />
      <Show when={props.grant.backend === "wasm" && rows().length > 0}>
        <p class={SANDBOX_NOTE} data-sandbox="wasm"><Glyph name="lock" /> <em>{SANDBOX_LINE}</em></p>
      </Show>
      <Show when={rows().length > 0}>
        <ul class={PP_LIST}>
          <For each={rows()}>
            {(r) => (
              <li class={PP_ROW} data-grant={r.key}>
                <Glyph name={r.icon} class={PP_ICON} />
                <div class={NMAIN}>
                  <b>{r.title}</b>
                  <span class={MP_VALS}>
                    <For each={r.values}>
                      {(v, i) => (
                        <>
                          <Show when={r.key.startsWith("programs.")} fallback={<span class={MP_VAL}>{v}</span>}>
                            <span class={MP_VAL} title={program(v).where} data-anchor={grantProgramAnchor(programNameOf(v))}>{v}</span>
                            <span class={PLABELS} data-program={programNameOf(v)}>
                              <span class={PLABEL}>{RUNS_AS_YOU}</span>
                              <Show when={program(v).flag?.large}>
                                {(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}
                              </Show>
                              <span class={NMETA}>{program(v).where}</span>
                            </span>
                          </Show>
                          <IconButton
                            icon="x"
                            size="small"
                            label={st("touch.revokeLabel", { entry: v })}
                            data-action="revoke-grant"
                            data-grant-entry={v}
                            onPress={() => { ask(r.key, v, i()); }}
                          />
                        </>
                      )}
                    </For>
                  </span>
                  <Show when={r.note}>{(n) => <span class={NMETA}>{n()}</span>}</Show>
                </div>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={none().length > 0}>
        <div class={PP_NONE} data-grant-none={none().join(" ")}>
          <For each={none()}>{(k) => <span class={PP_NONE_CHIP}>{st(`touch.none.${k}`)}</span>}</For>
        </div>
      </Show>
      <output class={`block ${PP_NOTE}`} data-revoked="">{said() ?? ""}</output>
      <Dialog
        open={asked() !== null}
        title={st("touch.confirmTitle", { entry: asked()?.shown ?? "" })}
        size="small"
        data-dialog="revoke-grant"
        onClose={close}
      >
        <Show when={asked()}>{(a) => <p class="m-0 text-sm">{stops(a())}</p>}</Show>
        <Show when={failure()}>
          {(m) => <p class="m-0 text-xs text-bad-text" role="alert" data-revoke-error="">{m()}</p>}
        </Show>
        <div class="flex items-center justify-end gap-2">
          <Button data-action="cancel-revoke" disabled={busy()} onPress={close}>{st("touch.cancel")}</Button>
          <Button tone="danger" data-action="confirm-revoke" disabled={busy()} onPress={() => void revoke()}>
            {busy() ? st("touch.revoking") : st("touch.confirm")}
          </Button>
        </div>
      </Dialog>
    </section>
  );
}
