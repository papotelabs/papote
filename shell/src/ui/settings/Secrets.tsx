// Settings › Security › Secrets, `/settings/security/secrets` (mockup generic/settings-secrets.html; wiki: Secrets ›
// As built): the store's state with Lock now or Unlock…, what unlocks it (the OS vault or a
// master password: set, change, switch back), and the secrets kept, by plugin. For the whole
// Papote: the snapshot only picks the frame and whose plugin pages the list leads to. Follows the
// topic `secrets`; never a value. Not drawn, for want of data: when the password was set, when
// each secret was set and how often it was used, and the mockup's "Empty the store" (no method).

import type { PluginMark } from "@bindings/PluginMark";
import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createResource, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf } from "../../state/client";
import { usePlugins } from "../../state/plugins";
import { followLink, navigate, pluginSettingsHref } from "../../state/router";
import { heldCount, secretsErrorText, storeStateOf } from "../../state/secretRules";
import { listSecrets, lockStore, useSecrets } from "../../state/secrets";
import { secx, secxCount } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { Button, ButtonLink, Glyph, RadioGroup } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { LOADING_LINE, NMAIN, NMETA, NOTICE_BAD } from "../look";
import { SX_FACTS, SX_ITEM, SX_LIST, SX_REF, SX_RING, SX_STATE, SX_WARN } from "../secrets/look";
import { CARD, NOTE_LINE, SETROW, SETTINGS_MAIN } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { PluginLogo } from "./PluginLogo";
import { keptSecretEntries, storeEntries } from "./settingsMenus";
import { ChangePasswordDialog, NewPasswordForm, ToVaultDialog } from "./SecretsForms";

export function Secrets(props: { snapshot: WorkspaceSnapshot }) {
  const topic = useSecrets();
  return (
    <div class={SETTINGS_MAIN} data-settings-page="secrets">
      <SettingsHead title={pageLabel("security/secrets")} scope="all" scopeTitle={secx("page.scopeTitle")} lead={secx("page.lede")} />
      <Switch>
        <Match when={topic().status === "error"}>
          <div class={NOTICE_BAD} role="alert" data-view-error="secrets">{secx("page.failed", { message: topic().error ?? "" })}</div>
          <InvestigateError surface="settings" area="Secrets" message={secx("page.failed", { message: topic().error ?? "" })} />
        </Match>
        <Match when={topic().data}>
          {(data) => (
            <>
              <StoreCard status={data().status} set={data().set} />
              <KeyCard status={data().status} />
              <KeptCard status={data().status} set={data().set} snapshot={props.snapshot} />
            </>
          )}
        </Match>
        <Match when={true}>
          <output class={LOADING_LINE}>{secx("page.loading")}</output>
        </Match>
      </Switch>
    </div>
  );
}

function StoreCard(props: { status: SecretStoreStatus; set: Record<string, string[]> }) {
  const state = () => storeStateOf(props.status);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const lock = async () => {
    setBusy(true);
    setError(null);
    try {
      await lockStore();
    } catch (err) {
      setError(secretsErrorText(err, messageOf));
    } finally {
      setBusy(false);
    }
  };
  const held = () => heldCount(props.set);
  const holds = () => {
    if (props.status.locked) return secx("store.holdsLocked");
    const h = held();
    return secx("store.holdsValue", { secrets: secxCount("store.secrets", h.count), plugins: secxCount("store.plugins", h.plugins) });
  };
  // Amber when something must be done first (unlock, or set a password with no vault); not before
  // a store in the vault exists, which the first secret creates by itself.
  const tone = () => {
    const s = state();
    if (s === "problem") return "bad";
    if (s === "locked" || (s === "not-created" && props.status.mode === "password")) return "lock";
    return "ok";
  };
  return (
    <section class={CARD} aria-labelledby="secx-store-h" id="secret-store">
      <h2 id="secx-store-h">{secx("store.h")}</h2>
      <div
        class={SX_STATE}
        data-tone={tone()}
        data-store-state={state()}
        ref={(el) => { contextMenu(el, () => storeEntries(state(), busy(), { unlock: () => { askUnlock(); }, lock: () => void lock() })); }}
      >
        <span class={SX_RING} aria-hidden="true"><Glyph name="lock" /></span>
        <div class={NMAIN}>
          <Switch>
            <Match when={state() === "problem" && props.status.problem}>
              {(p) => <b>{secx(`problem.${p()}`)}</b>}
            </Match>
            <Match when={state() === "not-created"}>
              <b>{secx("store.notCreated")}</b>
              <span class={NMETA}>{props.status.mode === "vault" ? secx("store.notCreatedVault") : secx("store.notCreatedMeta")}</span>
            </Match>
            <Match when={state() === "locked"}>
              <b>{secx("store.locked")}</b>
              <span class={NMETA}>{secx("store.lockedMeta")}</span>
            </Match>
            <Match when={state() === "vault"}>
              <b>{secx("store.vault")}</b>
              <span class={NMETA}>{secx("store.vaultMeta")}</span>
            </Match>
            <Match when={true}>
              <b>{secx("store.open")}</b>
              <span class={NMETA}>{state() === "novault-open" ? secx("store.novault") : secx("store.openMeta")}</span>
            </Match>
          </Switch>
        </div>
        <Show when={state() === "locked"}>
          <Button tone="primary" data-action="unlock-store" onPress={() => { askUnlock(); }}>{secx("store.unlock")}</Button>
        </Show>
        <Show when={state() === "open" || state() === "novault-open"}>
          <Button disabled={busy()} data-action="lock-store" onPress={() => void lock()}>{secx("store.lockNow")}</Button>
        </Show>
      </div>
      <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="settings" area="Secrets" message={m()} /></>}</Show>
      <dl class={SX_FACTS}>
        <div><dt>{secx("store.file")}</dt><dd>{secx("store.fileValue")}</dd></div>
        <div><dt>{secx("store.holds")}</dt><dd data-held={held().count}>{holds()}</dd></div>
        <div><dt>{secx("store.encryption")}</dt><dd>XChaCha20-Poly1305</dd></div>
      </dl>
    </section>
  );
}

function KeyCard(props: { status: SecretStoreStatus }) {
  const [picking, setPicking] = createSignal(false);
  const [changing, setChanging] = createSignal(false);
  const [toVault, setToVault] = createSignal(false);
  const [said, setSaid] = createSignal<string | null>(null);
  const vaultMode = () => props.status.mode === "vault";
  const done = () => {
    setPicking(false);
    setSaid(secx("key.saved"));
  };
  const options = () => [
    { value: "vault", label: secx("key.vault"), badge: secx("key.vaultDefault"), detail: secx("key.vaultMeta") },
    { value: "password", label: secx("key.password"), detail: secx("key.passwordMeta") },
  ];
  return (
    <section class={CARD} aria-labelledby="secx-key-h" id="secret-key">
      <div>
        <h2 id="secx-key-h">{secx("key.h")}</h2>
        <p class="text-xs text-muted">{secx("key.lede")}</p>
      </div>
      <Switch>
        <Match when={vaultMode()}>
          <RadioGroup
            aria-labelledby="secx-key-h"
            value={picking() ? "password" : "vault"}
            options={options()}
            data-field="key-mode"
            onChange={(v) => { setPicking(v === "password"); setSaid(null); }}
          />
          <Show when={picking()}>
            <NewPasswordForm submitLabel={secx("key.use")} note={secx("key.useNote")} onCancel={() => { setPicking(false); }} onDone={done} />
          </Show>
        </Match>
        <Match when={!props.status.created}>
          <Show when={!props.status.vaultAvailable}>
            <div class={SX_WARN}><Glyph name="triangle-alert" /><span>{secx("key.noVault")}</span></div>
          </Show>
          <NewPasswordForm submitLabel={secx("key.use")} onDone={done} />
        </Match>
        <Match when={true}>
          <Show when={!props.status.vaultAvailable}>
            <div class={SX_WARN}><Glyph name="triangle-alert" /><span>{secx("key.noVault")}</span></div>
          </Show>
          <div>
            <div class={SETROW}>
              <div class={NMAIN}><b>{secx("key.passwordRow")}</b><span class={NMETA}>{secx("key.passwordRowMeta")}</span></div>
              <Button data-action="change-master-password" onPress={() => { setChanging(true); setSaid(null); }}>{secx("key.change")}</Button>
            </div>
            <Show when={props.status.vaultAvailable}>
              <div class={SETROW}>
                <div class={NMAIN}><b>{secx("key.toVault")}</b><span class={NMETA}>{secx("key.toVaultMeta")}</span></div>
                <Button data-action="switch-to-vault" onPress={() => { setToVault(true); setSaid(null); }}>{secx("key.toVaultButton")}</Button>
              </div>
            </Show>
          </div>
          <div class={SX_WARN}><Glyph name="triangle-alert" /><span>{secx("key.forgot")}</span></div>
        </Match>
      </Switch>
      <output class="block m-0 text-xs text-muted">{said() ?? ""}</output>
      <ChangePasswordDialog open={changing()} onClose={() => { setChanging(false); }} />
      <ToVaultDialog open={toVault()} locked={props.status.locked} onClose={() => { setToVault(false); }} />
    </section>
  );
}

function KeptCard(props: { status: SecretStoreStatus; set: Record<string, string[]>; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const plugins = usePlugins(slug);
  const owners = () => Object.keys(props.set).filter((p) => (props.set[p]?.length ?? 0) > 0).sort((a, b) => a.localeCompare(b));
  return (
    <section class={CARD} aria-labelledby="secx-list-h" id="secrets-kept">
      <div class="flex flex-wrap items-baseline gap-2">
        <h2 id="secx-list-h">{secx("list.h")}</h2>
        <span class="text-xs text-muted">{secx("list.lede")}</span>
      </div>
      <Switch>
        <Match when={props.status.locked}>
          <p class="m-0 text-sm text-muted">{secx("list.locked")}</p>
        </Match>
        <Match when={owners().length === 0}>
          <p class="m-0 text-sm text-muted" data-empty="secrets">{secx("list.empty")}</p>
        </Match>
        <Match when={true}>
          <ul class={SX_LIST}>
            <For each={owners()}>
              {(plugin) => (
                <PluginKept
                  plugin={plugin}
                  ids={props.set[plugin] ?? []}
                  name={plugins().data?.plugins[plugin]?.name ?? plugin}
                  logo={plugins().data?.plugins[plugin]?.logo}
                  icon={plugins().data?.plugins[plugin]?.icon}
                  mark={plugins().data?.plugins[plugin]?.mark}
                  workspace={slug()}
                  workspaceName={props.snapshot.workspace.name}
                />
              )}
            </For>
          </ul>
        </Match>
      </Switch>
      <div class={NOTE_LINE}><Glyph name="lock" /><span>{secx("list.note")}</span></div>
    </section>
  );
}

/** One plugin's set secrets: their labels from `secrets.list` (the ids while it loads or fails). */
function PluginKept(props: { plugin: string; ids: string[]; name: string; logo: string | undefined; icon: string | undefined; mark: PluginMark | undefined; workspace: string; workspaceName: string }) {
  const [list] = createResource(() => `${props.plugin}\n${props.ids.join(",")}`, () => listSecrets(props.plugin));
  const labelOf = (id: string) => {
    if (list.state !== "ready") return id;
    return list().secrets.find((s) => s.id === id)?.label ?? id;
  };
  const href = () => pluginSettingsHref(props.plugin, props.workspace);
  return (
    <For each={props.ids}>
      {(id) => (
        <li
          class={SX_ITEM}
          data-secret={`secret:${props.plugin}/${id}`}
          ref={(el) => {
            contextMenu(el, () => keptSecretEntries({ reference: `secret:${props.plugin}/${id}`, pluginName: props.name }, () => { navigate(href()); }));
          }}
        >
          <PluginLogo plugin={props.plugin} name={props.name} logo={props.logo} icon={props.icon} mark={props.mark} size="sm" />
          <div class={NMAIN}>
            <b>{labelOf(id)}</b>
            <span class={SX_REF}>secret:{props.plugin}/{id}</span>
          </div>
          <div class="secx-acts flex flex-wrap justify-end gap-1">
            <ButtonLink
              href={href()}
              aria-label={secx("list.openLabel", { plugin: props.name, workspace: props.workspaceName })}
              onPress={(e) => { followLink(e, href()); }}
            >
              {secx("list.open", { plugin: props.name })}
            </ButtonLink>
          </div>
        </li>
      )}
    </For>
  );
}
