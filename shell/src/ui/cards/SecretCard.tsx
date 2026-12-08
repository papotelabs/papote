// The `secret` card (`papote.show_secret`), as core-cards.html's #k-secret draws it: the label and
// the reference (`secret:<plugin>/<id>`), dots for the value, then Show and Copy, which ask the
// store for the value on the press (`secrets.reveal`). Show writes it into the page, never into a
// signal or a store, and hides it after 30 s, on Hide, on leaving the conversation and when Papote
// loses focus. Copy puts it on the clipboard and clears it after 30 s if it still holds it, with
// the countdown (state/clipboardGuard.ts keeps a digest, not the value). A locked store shows the
// locked line with Unlock…. The agent never sees the value. A right-click offers Show or Hide and
// Copy, the buttons' own (cardMenus.ts): no other copy of the value, nor of the card's text.

import type { Card } from "@bindings/Card";
import { cx } from "../lib/native";
import { Match, Show, Switch, createSignal, createUniqueId, onCleanup, onMount } from "solid-js";
import { secretClipboard } from "../../state/clipboardGuard";
import { messageOf } from "../../state/client";
import { secretRefOf, secretsErrorText, secretsRefusalOf } from "../../state/secretRules";
import { createCountdown } from "../../state/secretReveal";
import { revealSecret, useSecrets } from "../../state/secrets";
import { secx } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { KSECRET, LINE_MUTED, XCARD, XCARD_BODY, XCARD_FOOT, XCARD_HEAD } from "./look";
import { Button, Glyph } from "../lib";
import { BADGE_CORE, PLUG_ICO } from "../look";
import { SX_CARD_LOCKED, SX_COPIED, SX_LEFT, SX_LEFT_ON, SX_SHOWN } from "../secrets/look";
import { contextMenu } from "../lib/contextMenu";
import { secretEntries } from "./cardMenus";

type SecretRecord = Extract<Card, { kind: "secret" }>;

export function SecretCard(props: { card: SecretRecord }) {
  const data = () => props.card.data;
  const topic = useSecrets();
  const locked = () => topic().data?.status.locked ?? false;
  const whyId = createUniqueId();
  const [shown, setShown] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  let valueEl: HTMLSpanElement | undefined;

  /** Wipes the value from the page. */
  const wipe = () => {
    if (valueEl) valueEl.textContent = "";
    setShown(false);
  };
  const countdown = createCountdown(wipe);
  const hide = () => {
    countdown.stop();
    wipe();
  };

  // Hidden when Papote loses focus or the page is hidden, and when the card goes (leaving the conversation).
  onMount(() => {
    const away = () => { if (shown()) hide(); };
    const hidden = () => { if (document.visibilityState === "hidden") away(); };
    window.addEventListener("blur", away);
    document.addEventListener("visibilitychange", hidden);
    onCleanup(() => {
      window.removeEventListener("blur", away);
      document.removeEventListener("visibilitychange", hidden);
    });
  });
  // The value may come back after the card went (the person left the conversation) or after
  // Papote lost focus, when `away` has already run: it is then never written.
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    hide();
  });
  const mayShow = () => !disposed && document.hasFocus() && document.visibilityState !== "hidden";

  const unlock = () => {
    const ref = secretRefOf(data().secret);
    askUnlock(ref === null ? { secret: data().secret } : { plugin: ref.plugin, secret: data().secret });
  };
  const failed = (err: unknown) => {
    if (secretsRefusalOf(err) === "locked") {
      unlock();
      return;
    }
    setError(secx("card.failed", { message: secretsErrorText(err, messageOf) }));
  };

  const show = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      const value = await revealSecret(props.card.id, "show");
      if (!mayShow()) return;
      if (valueEl) valueEl.textContent = value;
      setShown(true);
      countdown.start();
    } catch (err) {
      failed(err);
    } finally {
      setBusy(false);
    }
  };
  const copy = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      const value = await revealSecret(props.card.id, "copy");
      try {
        await secretClipboard.copy(props.card.id, value);
      } catch (err) {
        setError(secx("card.copyFailed", { message: messageOf(err) }));
      }
    } catch (err) {
      failed(err);
    } finally {
      setBusy(false);
    }
  };

  const copyLeft = () => secretClipboard.left(props.card.id);
  const copyEnded = () => secretClipboard.ended(props.card.id);

  return (
    <fieldset
      ref={(el) => {
        contextMenu(el, () => secretEntries(
          { shown: shown(), busy: busy(), locked: locked() },
          { show: () => void show(), hide, copy: () => void copy() },
        ));
      }}
      class={cx(XCARD, "m-0 min-inline-0 p-0")}
      aria-label={secx("card.label", { label: data().label })}
      data-secret={data().secret}
      data-secret-shown={shown() ? "" : undefined}
    >
      <div class={XCARD_HEAD}>
        <span class={PLUG_ICO} aria-hidden="true"><Glyph name="key" /></span>
        <b>{data().label}</b>
        <span class="font-mono text-xs text-muted [overflow-wrap:anywhere]">{data().secret}</span>
        <span class="flex-1" />
        <span class={BADGE_CORE}>{secx("card.badge")}</span>
      </div>
      <div class={XCARD_BODY}>
        <Show when={locked() && !shown()}>
          <div class={SX_CARD_LOCKED} data-secret-locked="">
            <Glyph name="lock" /> {secx("card.locked")}
            <span class="flex-1" />
            <Button tone="primary" data-action="unlock-secret" onPress={unlock}>{secx("setting.unlock")}</Button>
          </div>
        </Show>
        {/* The value is written into this span on Show and wiped on hide; it is never in a signal. */}
        <div class={SX_SHOWN} hidden={!shown()} data-secret-value="" data-no-selection-copy="" onCopy={(e) => { e.preventDefault(); }}>
          <span ref={valueEl} class="min-inline-0 [overflow-wrap:anywhere]" />
          <span class={SX_LEFT} aria-live="off">{secx("card.hidesIn", { seconds: countdown.left() })}</span>
        </div>
        <Show when={!shown() && !locked()}>
          <div class={KSECRET}><span aria-hidden="true">●●●●●●●●●●●●●●●●●●●●●●●●</span><span class="sr-only">{secx("card.hiddenValue")}</span></div>
        </Show>
        <Switch>
          <Match when={copyLeft() > 0}>
            <output class={SX_COPIED} data-secret-copied="">
              {secx("card.copied")}
              <span class={SX_LEFT_ON}>{secx("card.clearsIn", { seconds: copyLeft() })}</span>
            </output>
          </Match>
          <Match when={copyEnded()}>
            {(ended) => <output class={LINE_MUTED}>{ended() === "cleared" ? secx("card.cleared") : secx("card.kept")}</output>}
          </Match>
        </Switch>
        <Show when={error()}>{(m) => <span class="text-xs text-bad-text" role="alert">{m()}</span>}</Show>
        <span class={LINE_MUTED} id={whyId}>{secx("card.rules")} · {secx("card.never")}</span>
      </div>
      <Show when={!locked() || shown()}>
        <div class={XCARD_FOOT}>
          <Show
            when={shown()}
            fallback={<Button icon="eye" disabled={busy()} aria-describedby={whyId} data-action="secret-show" onPress={() => void show()}>{secx("card.show")}</Button>}
          >
            <Button icon="eye" aria-describedby={whyId} data-action="secret-hide" onPress={hide}>{secx("card.hide")}</Button>
          </Show>
          <Button icon="copy" disabled={busy()} aria-describedby={whyId} data-action="secret-copy" onPress={() => void copy()}>{secx("card.copy")}</Button>
        </div>
      </Show>
    </fieldset>
  );
}
