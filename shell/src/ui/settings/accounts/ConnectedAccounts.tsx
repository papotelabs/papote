// Settings › Security › Connected accounts, `/settings/security/connected-accounts` (design:
// Connected accounts › 7; mockup accounts/Connected accounts), shown only while the experimental
// flag `connectedAccounts` is on (SettingsView draws the note when it is off). For the whole
// Papote: the snapshot only picks the frame. A banner with Unlock while the secret store is
// locked, then one group per provider (ProviderGroup.tsx) with its accounts, Connect, the wait for
// the browser and Advanced. Follows the topic `accounts`; never a token or a client secret.

import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import { groupByProvider } from "../../../state/accountRules";
import { useAccounts } from "../../../state/accounts";
import { acx } from "../../../state/accountStrings";
import { useSecrets } from "../../../state/secrets";
import { ACCOUNTS_PAGE } from "../../../state/settingsCategories";
import { askUnlock } from "../../../state/unlockPrompt";
import { Button, Glyph } from "../../lib";
import { LOADING_LINE, NOTICE_BAD, NOTICE_INFO } from "../../look";
import { SETTINGS_MAIN } from "../look";
import { SettingsHead } from "../SettingsHead";
import { pageLabel } from "../settingsViewStrings";
import { AC_LOCKED } from "./look";
import { ProviderGroup } from "./ProviderGroup";

/** Takes no props: the page is the same in every workspace's frame. */
export function ConnectedAccounts() {
  // Try again drops the subscription and takes a new one.
  const [active, setActive] = createSignal(true);
  const topic = useAccounts(active);
  const retry = () => { setActive(false); setActive(true); };
  const secrets = useSecrets();
  const locked = () => secrets().data?.status.locked === true;
  /** What the last sign-out said, above the groups: its row is gone. */
  const [said, setSaid] = createSignal<string | null>(null);
  const groups = createMemo(() => {
    const data = topic().data;
    return data === undefined ? [] : groupByProvider(data);
  });
  // Each change sets the lists whole: the groups are kept by provider id, so an open Advanced or a
  // typed client id stays.
  const ids = () => groups().map((g) => g.provider.id);
  const groupOf = (id: string) => groups().find((g) => g.provider.id === id);
  return (
    <div class={SETTINGS_MAIN} data-settings-page="connected-accounts">
      <SettingsHead title={pageLabel(ACCOUNTS_PAGE)} scope="all" scopeTitle={acx("page.scopeTitle")} lead={acx("page.lead")} />
      <Show when={locked()}>
        <div class={AC_LOCKED} role="status" data-accounts-locked="">
          <Glyph name="lock" />
          <span>{acx("locked.text")}</span>
          <Button tone="primary" size="small" data-action="unlock-store" onPress={() => { askUnlock(); }}>{acx("locked.unlock")}</Button>
        </div>
      </Show>
      <output class="block text-sm text-muted empty:hidden" data-part="accounts-said">{said() ?? ""}</output>
      <Switch>
        <Match when={topic().status === "error" && topic().data === undefined}>
          <div class={NOTICE_BAD} role="alert" data-view-error="accounts">
            {acx("page.failed", { error: topic().error ?? "" })}{" "}
            <Button data-action="accounts-retry" onPress={retry}>{acx("page.retry")}</Button>
          </div>
        </Match>
        <Match when={topic().data === undefined}>
          <output class={LOADING_LINE}>{acx("page.loading")}</output>
        </Match>
        <Match when={groups().length === 0}>
          <p class={NOTICE_INFO} data-empty="providers">{acx("page.noProviders")}</p>
        </Match>
        <Match when={true}>
          <For each={ids()}>
            {(id) => <Show when={groupOf(id)}>{(group) => <ProviderGroup group={group()} locked={locked()} onSaid={setSaid} />}</Show>}
          </For>
        </Match>
      </Switch>
    </div>
  );
}
