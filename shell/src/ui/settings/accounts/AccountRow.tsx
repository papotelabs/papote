// One account of Settings › Connected accounts (mockup accounts/Connected accounts): its first
// letter, its email (or name), what it lets plugins do, the scopes still missing, which plugins use
// it in which workspaces, its status badge, Reconnect and Sign out (SignOutDialog.tsx). Reconnect
// is the main button when the account asks for it (it must sign in again, or lacks a scope).

import type { AccountView } from "@bindings/AccountView";
import type { ProviderView } from "@bindings/ProviderView";
import { For, Show, createSignal } from "solid-js";
import { accountBadge, asksReconnect, missingScopes, scopeSummary } from "../../../state/accountRules";
import { acx } from "../../../state/accountStrings";
import { workspaces } from "../../../state/client";
import { markOf } from "../../../state/mcpLinkRules";
import { Button } from "../../lib";
import { NMAIN, NMETA } from "../../look";
import { connects } from "./connect";
import { AC_ACTS, AC_BADGE, AC_MARK, AC_ROW, AC_USED, AC_USES } from "./look";
import { SignOutDialog } from "./SignOutDialog";

/** A workspace's name by its slug; the slug when it is not listed (removed since). */
export function workspaceName(slug: string): string {
  return workspaces.list.find((w) => w.slug === slug)?.name ?? slug;
}

export function AccountRow(props: { account: AccountView; provider: ProviderView; locked: boolean; busy: boolean; onSaid: (text: string | null) => void }) {
  const [signingOut, setSigningOut] = createSignal(false);
  const badge = () => accountBadge(props.account.status, props.locked);
  const reconnectFirst = () => asksReconnect(props.account.status);
  const reconnect = () => {
    props.onSaid(null);
    void connects.start(props.provider, props.account.id);
  };
  return (
    <li class={AC_ROW} data-account={props.account.id} data-status={props.account.status}>
      <span class={AC_MARK} aria-hidden="true">{markOf(props.account.label)}</span>
      <div class={NMAIN}>
        <b class="[overflow-wrap:anywhere]">{props.account.label}</b>
        <span class={NMETA} data-part="scopes">{scopeSummary(props.account, props.provider)}</span>
        <Show when={props.account.scopesWanted.length > 0}>
          <span class={NMETA} data-part="scopes-missing">{acx("account.missing", { scopes: missingScopes(props.account.scopesWanted, props.provider.scopes) })}</span>
        </Show>
        <Show when={props.account.words}>
          {(w) => <span class={NMETA} data-part="status-words">{w()}</span>}
        </Show>
        <Show when={props.account.usedBy.length > 0} fallback={<span class={NMETA} data-part="used-none">{acx("account.usedNone")}</span>}>
          <div class={AC_USED}>
            <span id={`account-${props.account.id}-used`}>{acx("account.usedBy")}</span>
            <ul class={AC_USES} aria-labelledby={`account-${props.account.id}-used`} data-part="used-by">
              <For each={props.account.usedBy}>
                {(use) => <li data-use={`${use.workspace}/${use.plugin}`}><b>{use.plugin}</b> · {workspaceName(use.workspace)}</li>}
              </For>
            </ul>
          </div>
        </Show>
      </div>
      <div class={AC_ACTS}>
        <span class={AC_BADGE[badge().tone]} data-badge={badge().state}>{badge().text}</span>
        <Button
          size="small"
          tone={reconnectFirst() ? "primary" : undefined}
          emphasis={reconnectFirst() ? undefined : "low"}
          icon="refresh-cw"
          disabled={props.busy || props.provider.needsOwnClient}
          aria-label={acx("account.reconnectLabel", { account: props.account.label })}
          data-action="account-reconnect"
          onPress={reconnect}
        >
          {acx("account.reconnect")}
        </Button>
        <Button
          size="small"
          emphasis="low"
          aria-label={acx("account.signOutLabel", { account: props.account.label })}
          data-action="account-sign-out"
          onPress={() => { setSigningOut(true); }}
        >
          {acx("account.signOut")}
        </Button>
      </div>
      <SignOutDialog open={signingOut()} account={props.account} provider={props.provider} onClose={() => { setSigningOut(false); }} onSaid={props.onSaid} />
    </li>
  );
}
