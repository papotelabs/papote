// Settings › Papote › General › Remote backend: which backend the desktop app is connected to, and
// the form to point it at a Papote server on another machine (address + access key) or back at its
// own. Drawn only inside the desktop app (state/external.ts `isTauri`). A change is saved at once
// and applies after a restart. The key is held in this signal only until the save call returns, and
// never kept; the address typed is kept on this machine until saved (state/kept.ts).

import { Show, createEffect, createSignal, on, onMount, untrack } from "solid-js";
import { remoteBackendOn } from "../../state/experimental";
import { isTauri } from "../../state/external";
import { keptRead, keptSignal } from "../../state/kept";
import { addressProblem, createRemoteBackend, keyProblem, savedKeyApplies, type RemoteBridge, type RemoteOutcome, type RemoteSeam, type RemoteStatus } from "../../state/remoteBackend";
import { rbt } from "../../state/remoteBackendStrings";
import { Button, Heading, Text, TextField } from "../lib";
import { FORM_ERROR, NOTICE_BAD } from "../look";
import { keepableAddress } from "./formDrafts";
import { CARD, RB_FORM, RB_SAID, WS_ACTIONS } from "./look";

/**
 * Whether the section is drawn: only in the desktop app, and while the Remote backend flag is on.
 * `always` (the key-refused dialog of ConnectionBanner, reached only with a remote active) draws it
 * whatever the flag says now. Flag off with a change waiting for a restart, only that notice shows.
 */
export function RemoteBackend(props: { bridge?: RemoteBridge; seam?: RemoteSeam; always?: boolean }) {
  return (
    <Show when={isTauri()}>
      <RemoteBackendCard bridge={props.bridge} seam={props.seam} always={props.always === true} />
    </Show>
  );
}

/** The address as typed, over the saved one; null: nothing typed. */
const typedAddress = keptSignal<string | null>("settings.remote.address", null, keptRead.text(2000), { draft: true });

/** `bridge` and `seam` are for tests: the Tauri bridge for the read, the launch seam for the changes. */
function RemoteBackendCard(props: { bridge?: RemoteBridge; seam?: RemoteSeam; always: boolean }) {
  const api = createRemoteBackend(untrack(() => props.bridge), untrack(() => props.seam));
  const [status, setStatus] = createSignal<RemoteStatus | null>(null);
  const [loadError, setLoadError] = createSignal<string | null>(null);
  // The address typed is kept on this machine until saved; the access key never is.
  // An address with a credential in it shows while the page lives but is not kept (keepableAddress).
  const [keptAddress, setKeptAddress] = typedAddress;
  const [address, setShownAddress] = createSignal(untrack(keptAddress));
  const setAddress = (v: string | null): void => { setShownAddress(v); setKeptAddress(v !== null && keepableAddress(v) ? v : null); };
  const [key, setKey] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  const [done, setDone] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [restarting, setRestarting] = createSignal(false);

  const addressText = () => address() ?? status()?.address ?? "";
  const readOnly = () => status()?.active === "env";

  const apply = (outcome: RemoteOutcome, doneKey: "done" | "cleared"): void => {
    if (outcome.ok) {
      setStatus(outcome.status);
      setAddress(null);
      setDone(rbt(doneKey));
    } else {
      setError(outcome.message);
    }
  };

  // The latest load wins: an answer that arrives after a newer call was made is dropped.
  let loads = 0;
  const load = async () => {
    const mine = ++loads;
    setLoadError(null);
    const outcome = await api.get();
    if (mine !== loads) return;
    if (outcome.ok) setStatus(outcome.status);
    else setLoadError(outcome.message);
  };
  onMount(() => { void load(); });
  // The app tells again whether a restart applies the flag, once the flag has changed.
  createEffect(on(remoteBackendOn, () => { void load(); }, { defer: true }));
  const shown = () => props.always || remoteBackendOn();

  const save = async () => {
    const current = status();
    if (busy() || current === null) return;
    setError(null);
    setDone(null);
    const bad = addressProblem(addressText()) ?? keyProblem(key(), savedKeyApplies(current, addressText()));
    if (bad !== null) { setError(rbt(bad)); return; }
    setBusy(true);
    const typed = key();
    setKey("");
    const outcome = await api.save(addressText(), typed);
    setBusy(false);
    apply(outcome, "done");
  };

  const clear = async () => {
    if (busy()) return;
    setError(null);
    setDone(null);
    setBusy(true);
    setKey("");
    const outcome = await api.clear();
    setBusy(false);
    apply(outcome, "cleared");
  };

  const restart = async () => {
    setRestarting(true);
    setError(await api.restart());
    setRestarting(false);
  };

  const now = (s: RemoteStatus): string => {
    if (s.active === "env") return rbt("now.env", { address: s.activeAddress ?? "" });
    if (s.active === "broken") return rbt("now.broken");
    if (s.activeAddress !== null) return rbt("now.remote", { address: s.activeAddress });
    return rbt("now.local");
  };

  const restartNotice = () => (
    <div class={WS_ACTIONS} data-part="remote-restart">
      <Text>{rbt("restart.notice")}</Text>
      <Button tone="primary" disabled={restarting()} data-action="restart-remote-backend" onPress={() => void restart()}>
        {restarting() ? rbt("restart.busy") : rbt("restart.button")}
      </Button>
    </div>
  );

  return (
    <Show
      when={shown()}
      fallback={
        <Show when={status()?.restartRequired === true}>
          <section class={CARD} data-settings-section="remote-backend-restart" aria-label={rbt("title")}>
            <Heading level={3}>{rbt("title")}</Heading>
            {restartNotice()}
            <Show when={error()}>{(m) => <p class={FORM_ERROR} role="alert" data-save-error="">{m()}</p>}</Show>
          </section>
        </Show>
      }
    >
    <section class={CARD} data-settings-section="remote-backend" aria-label={rbt("title")}>
      <div>
        <Heading level={3}>{rbt("title")}</Heading>
        <Text emphasis="low">{rbt("intro")}</Text>
      </div>
      <Show when={loadError()}>
        {(message) => (
          <div class={WS_ACTIONS}>
            <p class={FORM_ERROR} role="alert">{rbt("loadFailed", { message: message() })}</p>
            <Button data-action="retry-remote-backend" onPress={() => void load()}>{rbt("retry")}</Button>
          </div>
        )}
      </Show>
      <Show when={status() === null && loadError() === null}>
        <output class={RB_SAID}>{rbt("loading")}</output>
      </Show>
      <Show when={status()}>
        {(s) => (
          <>
            <div data-part="remote-now"><Text>{now(s())}</Text></div>
            <Show when={s().problem}>
              {(p) => <div class={NOTICE_BAD} role="alert" data-part="remote-problem">{rbt("problem", { message: p() })}</div>}
            </Show>
            <Show when={s().restartRequired}>{restartNotice()}</Show>
            <Show when={!readOnly()}>
              <form class={RB_FORM} novalidate autocomplete="off" onSubmit={(e) => { e.preventDefault(); void save(); }}>
                <TextField
                  label={rbt("address.label")}
                  name="remoteAddress"
                  data-setting="remoteAddress"
                  placeholder={rbt("address.placeholder")}
                  value={addressText()}
                  autocomplete="off"
                  spellcheck={false}
                  onInput={(v) => { setAddress(v); setError(null); setDone(null); }}
                />
                <TextField
                  type="password"
                  label={rbt("key.label")}
                  name="remoteKey"
                  data-setting="remoteKey"
                  placeholder={savedKeyApplies(s(), addressText()) ? rbt("key.saved") : rbt("key.placeholder")}
                  value={key()}
                  autocomplete="off"
                  spellcheck={false}
                  onInput={(v) => { setKey(v); setError(null); setDone(null); }}
                />
                <Text emphasis="low">{rbt("hint")}</Text>
                <Show when={error()}>
                  {(m) => <p class={FORM_ERROR} role="alert" data-save-error="">{m()}</p>}
                </Show>
                <div class={WS_ACTIONS}>
                  <Button type="submit" tone="primary" disabled={busy()} data-action="save-remote-backend">
                    {busy() ? rbt("saving") : rbt("save")}
                  </Button>
                  <Button disabled={busy() || (s().address === null && !s().keySet)} data-action="clear-remote-backend" onPress={() => void clear()}>
                    {rbt("useLocal")}
                  </Button>
                  <output class={RB_SAID}>{done() ?? ""}</output>
                </div>
              </form>
            </Show>
          </>
        )}
      </Show>
    </section>
    </Show>
  );
}
