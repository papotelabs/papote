// One provider of Settings › Connected accounts (mockup accounts/Connected accounts): its name and
// Connect, why it cannot connect yet (it needs the person's own client), the wait for the browser
// (mockup accounts/Waiting for browser sign-in) with Open the page again and Cancel, how the last
// sign-in ended, its accounts (AccountRow.tsx), then Advanced with the person's own client
// (ClientForm.tsx). The wait shows also for a sign-in another window started: Cancel ends it.

import type { ProviderView } from "@bindings/ProviderView";
import { For, Match, Show, Switch } from "solid-js";
import { lastConnectNote, type ProviderGroup as Group } from "../../../state/accountRules";
import { acx } from "../../../state/accountStrings";
import { Button, Glyph, Spinner } from "../../lib";
import { FORM_ERROR, NOTICE } from "../../look";
import { CARD } from "../look";
import { AccountRow } from "./AccountRow";
import { ClientForm } from "./ClientForm";
import { connects } from "./connect";
import { AC_HEAD, AC_LIST, AC_WAIT } from "./look";

export function ProviderGroup(props: { group: Group; locked: boolean; onSaid: (text: string | null) => void }) {
  const p = () => props.group.provider;
  const id = () => p().id;
  const flow = () => connects.entry(id());
  const waiting = () => connects.waiting(p());
  const note = () => (flow().quiet ? null : lastConnectNote(p()));
  const accountIds = () => props.group.accounts.map((a) => a.id);
  const accountOf = (account: string) => props.group.accounts.find((a) => a.id === account);
  const connect = () => {
    props.onSaid(null);
    void connects.start(p());
  };
  return (
    <section class={CARD} aria-labelledby={`accounts-${id()}-h`} id={`accounts-${id()}`} data-provider={id()}>
      <div class={AC_HEAD}>
        <h2 id={`accounts-${id()}-h`}>{p().name}</h2>
        <Button
          tone="primary"
          size="small"
          icon="plus"
          disabled={p().needsOwnClient || waiting()}
          aria-label={acx("provider.connectLabel", { provider: p().name })}
          aria-describedby={p().needsOwnClient ? `accounts-${id()}-needs` : undefined}
          data-action="account-connect"
          onPress={connect}
        >
          {acx("provider.connect")}
        </Button>
      </div>
      <Show when={p().needsOwnClient}>
        <p class={`${NOTICE} m-0`} id={`accounts-${id()}-needs`} data-part="needs-own-client">
          {p().words ?? acx("provider.needsClient", { provider: p().name })}
        </p>
      </Show>
      <Show when={waiting()}>
        <ConnectWait provider={p()} />
      </Show>
      <Show when={flow().error}>
        {(m) => <p class={`${FORM_ERROR} m-0`} role="alert" data-part="connect-error"><Glyph name="circle-alert" /> {m()}</p>}
      </Show>
      <Show when={!waiting() ? note() : null}>
        {(n) => <p class="m-0 text-xs text-muted" data-part="last-connect">{n()}</p>}
      </Show>
      <Show when={accountIds().length > 0} fallback={<p class="m-0 text-sm text-muted" data-empty="accounts">{acx("provider.empty", { provider: p().name })}</p>}>
        <ul class={AC_LIST}>
          <For each={accountIds()}>
            {(account) => (
              <Show when={accountOf(account)}>
                {(a) => <AccountRow account={a()} provider={p()} locked={props.locked} busy={waiting()} onSaid={props.onSaid} />}
              </Show>
            )}
          </For>
        </ul>
      </Show>
      <ClientForm provider={p()} />
    </section>
  );
}

/** The wait for the browser: what to do there, Open the page again (with the address this window was given) and Cancel. */
function ConnectWait(props: { provider: ProviderView }) {
  const id = () => props.provider.id;
  const e = () => connects.entry(id());
  const mine = () => e().phase === "waiting" && e().address !== null;
  return (
    <div class={AC_WAIT} role="status" data-account-wait={e().phase === "idle" ? "elsewhere" : e().phase}>
      <Spinner label={acx("wait.label")} />
      <span class="min-inline-0 flex-1">
        <Switch>
          <Match when={e().phase === "starting"}><b>{acx("wait.starting")}</b></Match>
          <Match when={mine()}><b>{acx("wait.title")}</b> {acx("wait.text", { provider: props.provider.name })}</Match>
          <Match when={true}>{acx("wait.elsewhere", { provider: props.provider.name })}</Match>
        </Switch>
      </span>
      <Show when={mine()}>
        <Button size="small" emphasis="low" data-action="account-reopen" onPress={() => void connects.reopen(id())}>
          {acx("wait.again")}
        </Button>
      </Show>
      <Button
        size="small"
        aria-label={acx("wait.cancelLabel", { provider: props.provider.name })}
        data-action="account-cancel"
        onPress={() => void connects.cancel(id())}
      >
        {acx("wait.cancel")}
      </Button>
    </div>
  );
}
