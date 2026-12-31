// The toasts (mockup generic/notifications.html, "A stack of toasts"), at most three. At regular
// width and up in the corner the person chose (Settings › Notifications › Advanced; bottom left by
// default; toastAnchor.ts places it), the newest nearest that corner's edge: first at a top corner,
// last at a bottom one, and so for the keyboard and a screen reader too, as the nodes are moved
// rather than drawn in another order (the top bar's way, barLayout.ts). On a phone, whatever the
// corner, full width above the bottom bar, newest last (nearest the composer), the older ones
// folded to their title. A toast that just moved takes no pointer's press for a moment
// (toastSettle.ts). Two kinds: a bell entry's (a conversation that needs you,
// an agent's message, a finished turn, a plugin's notice), its kind's colour on the start edge,
// staying until closed, answered or opened, or for its time with a draining bar; and a plugin
// view's own toast, with at most one action (Undo), which goes after its time; and the shell's own
// (the dev loop's failed rebuild, state/devLoopStart.ts), an alert that stays until closed. While the bell is
// open the stack steps aside: it would cover the dropdown, which lists the same entries. A press
// on a bell entry's toast, outside its buttons, opens what its row in the bell opens (its
// conversation, a notice's Activity, a plugin's link). A toast's right-click menu: Dismiss | Copy text.
// A failure that carries its cause (a view's or the shell's danger toast with `cause`, a notice
// that is no refusal) offers Investigate; a plain message does not. A refusal notice raises no
// toast at all (notificationRules.ts, quietNotice): the bell and Activity keep it.

import { For, Match, Show, Switch, createComputed, createEffect, on, onCleanup } from "solid-js";
import { externalTitle } from "../../state/external";
import { cutText } from "../../state/notificationRules";
import { hostOf } from "../../state/storePage";
import { entryTitle } from "../../state/bellLinks";
import { nt } from "../../state/notificationStrings";
import { bellOpen, openEntry } from "../../state/notifications";
import type { AppToast, BellToast, ViewToast } from "../../state/toastList";
import { toasts } from "../../state/toasts";
import { Button, IconButton } from "../lib";
import { InvestigateButton } from "../InvestigateButton";
import { contextMenu } from "../lib/contextMenu";
import { cx, inControl } from "../lib/native";
import { copyText } from "../lib/textMenu";
import { NMAIN } from "../look";
import { EntryMeta, KindSign } from "./BellEntry";
import { EntryActions } from "./EntryActions";
import { rowOpenOf, toastEntries } from "./frameMenus";
import { createBarLayout } from "./barLayout";
import { notificationPrefs } from "../../state/notificationPrefs";
import { applyToastPlace, placeToasts } from "./toastAnchor";
import { atBottom, sideOf } from "./toastPlace";
import { createSettleGuard } from "./toastSettle";
import { APP_TOAST, APP_TOAST_DETAIL, APP_TOAST_MARK, STACK, TOAST_ACTS, TOAST_DRAIN, TOAST_EDGE, TOAST_FACE, TOAST_OPENS, TOAST_TEXT, TOAST_TIMER, VIEW_TOAST } from "./bellLook";

/** A finished turn's text in a toast is cut to this (mockup: "the reply's first line, cut at 140 characters"). */
const TURN_TEXT_MAX = 140;

function CloseButton(props: { id: number }) {
  return <IconButton icon="x" size="small" label={nt("act.close")} onPress={() => { toasts.dismiss(props.id); }} />;
}

/** Declares a toast's right-click menu: Dismiss | Copy text (its words as shown). */
function toastMenu(el: HTMLElement, id: number, text: () => string): void {
  contextMenu(el, () => toastEntries(text(), { dismiss: () => { toasts.dismiss(id); }, copy: (t) => { void copyText(t); } }));
}

/** The person is selecting the toast's words: the release that ends the drag is no press on it. */
function selectingIn(el: HTMLElement): boolean {
  const s = window.getSelection();
  return s !== null && !s.isCollapsed && s.anchorNode !== null && el.contains(s.anchorNode);
}

/** Holding the pointer or focus on a toast stops its time. */
function holdHandlers(id: number) {
  const hold = (held: boolean) => { toasts.hold(id, held); };
  return {
    onPointerEnter: () => { hold(true); },
    onPointerLeave: () => { hold(false); },
    onFocusIn: () => { hold(true); },
    onFocusOut: (e: FocusEvent & { currentTarget: HTMLElement }) => {
      if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) hold(false);
    },
  };
}

function BellToastItem(props: { id: number; toast: BellToast }) {
  const n = () => props.toast.entry;
  const body = () => {
    const b = n().body;
    if (b === undefined) return null;
    return n().kind === "turn-finished" ? cutText(b, TURN_TEXT_MAX) : b;
  };
  const drain = () => props.toast.ms;
  const opening = () => rowOpenOf(n());
  // A press on the toast outside its buttons opens the entry, as a press on its row in the bell
  // does. For the pointer only: the toast's button (Answer, Open conversation) and the bell's row
  // are the keyboard's way, so the toast holds no button within a button.
  const openOnClick = (e: MouseEvent & { currentTarget: HTMLElement }) => {
    const o = opening();
    if (o === null || inControl(e) || selectingIn(e.currentTarget)) return;
    openEntry(n(), o.href);
  };
  return (
    <output
      ref={(el) => { toastMenu(el, props.id, () => [entryTitle(n()), body()].filter((t) => t !== null && t !== "").join("\n")); }}
      class={cx(TOAST_EDGE[n().kind], opening() !== null && TOAST_OPENS)}
      data-toast={props.id}
      data-entry={n().id}
      data-kind={n().kind}
      data-opens={opening()?.kind}
      onClick={openOnClick}
      {...holdHandlers(props.id)}
    >
      <span class={TOAST_FACE[n().kind]} aria-hidden="true"><KindSign kind={n().kind} /></span>
      <div class={NMAIN}>
        <b class="text-sm">{entryTitle(n())}</b>
        <Show when={body()}>{(b) => <span class={TOAST_TEXT} data-fold="">{b()}</span>}</Show>
        <span data-fold=""><EntryMeta entry={n()} when={false} /></span>
        <span data-fold=""><EntryActions entry={n()} class={TOAST_ACTS} /></span>
      </div>
      <CloseButton id={props.id} />
      <Show when={drain()}>
        {(ms) => (
          <span class={TOAST_TIMER} aria-hidden="true">
            <i class={TOAST_DRAIN} style={{ "animation-duration": `${ms()}ms` }} data-paused={props.toast.paused ? "" : undefined} />
          </span>
        )}
      </Show>
    </output>
  );
}

/** A view's toast: its time stops while the pointer or focus is on it. */
function ViewToastItem(props: { id: number; view: ViewToast }) {
  const shownAt = new Date();
  return (
    <output
      ref={(el) => { toastMenu(el, props.id, () => props.view.text); }}
      class={VIEW_TOAST}
      data-toast={props.id}
      data-tone={props.view.tone}
      title={`From ${props.view.from}`}
      {...holdHandlers(props.id)}
    >
      <div class={NMAIN}>
        <span class="text-sm">{props.view.text}</span>
        <span class="sr-only">, from {props.view.from}</span>
        {/* The buttons go under the words, never beside them: a column of their own squeezed a long message. */}
        <Show when={props.view.action !== null || props.view.cause !== undefined}>
          <span class={TOAST_ACTS} data-fold="">
            <Show when={props.view.action}>
              {(label) => (
                // An action that opens an address shows its host, and the whole address on hover (as a link: externalTitle).
                <Button data-action="toast-action" title={props.view.href ? externalTitle(props.view.href, label()) : undefined} onPress={() => { toasts.act(props.id); }}>
                  {label()}
                  <Show when={props.view.href}>
                    {(href) => <span class="ms-1 text-xs text-muted" data-host="">{hostOf(href())}<span aria-hidden="true"> ↗</span></span>}
                  </Show>
                </Button>
              )}
            </Show>
            {/* Only a failure that carries its cause: a plain message leaves nothing to look into. */}
            <Show when={props.view.cause}>
              {(cause) => <InvestigateButton context={() => ({ surface: "toast", message: props.view.text, details: { From: props.view.from, Cause: cause() }, at: shownAt })} />}
            </Show>
          </span>
        </Show>
      </div>
      <CloseButton id={props.id} />
    </output>
  );
}

/** The shell's own toast (the failed rebuild): an alert, staying until closed or its action pressed. */
function AppToastItem(props: { id: number; app: AppToast }) {
  const titleId = () => `toast-${props.id}-title`;
  const shownAt = new Date();
  return (
    <div
      ref={(el) => { toastMenu(el, props.id, () => [props.app.title, props.app.detail].filter((t) => t !== null).join("\n")); }}
      class={APP_TOAST}
      role="alert"
      aria-labelledby={titleId()}
      data-toast={props.id}
      data-tone={props.app.tone}
      data-app-toast=""
    >
      <Show when={props.app.tone === "danger"}>
        <span class={APP_TOAST_MARK} aria-hidden="true">!</span>
      </Show>
      <div class={NMAIN}>
        <b class="text-sm" id={titleId()}>{props.app.title}</b>
        <Show when={props.app.detail}>{(d) => <span class={APP_TOAST_DETAIL} data-fold="">{d()}</span>}</Show>
        <Show when={props.app.action}>
          {(label) => (
            <span class={TOAST_ACTS} data-fold="">
              <Button data-action="toast-action" onPress={() => { toasts.act(props.id); }}>{label()}</Button>
            </span>
          )}
        </Show>
        <Show when={props.app.tone === "danger"}>
          <span class={TOAST_ACTS} data-fold="">
            <InvestigateButton context={() => ({ surface: "toast", message: [props.app.title, props.app.detail].filter((t) => t !== null).join("\n"), at: shownAt })} />
          </span>
        </Show>
      </div>
      <CloseButton id={props.id} />
    </div>
  );
}

export function Toasts() {
  const layout = createBarLayout();
  const position = () => notificationPrefs.toastPosition;
  /** The stack stands on the window's bottom: a bottom corner's, or any on a phone. */
  const fromBottom = () => layout() !== "regular" || atBottom(position());
  /** The newest first, nearest its corner's edge. */
  const newestFirst = () => [...toasts.list].reverse();
  /** In the page's order, top first: the newest first at a top corner, last at the bottom. */
  const shown = () => (fromBottom() ? toasts.list : newestFirst());
  const justMoved = createSettleGuard(() => newestFirst().map((t) => t.id), () => (layout() === "regular" ? position() : "phone"));
  const stack = (el: HTMLElement) => {
    placeToasts(el);
    // Turning the order over (another window's choice of corner) moves the nodes, and a moved node
    // loses the focus: noted before the page changes, given back after.
    let focused: HTMLElement | null = null;
    createComputed(on(fromBottom, () => {
      const active = document.activeElement;
      focused = active instanceof HTMLElement && el.contains(active) ? active : null;
    }, { defer: true }));
    createEffect(on(fromBottom, () => {
      if (focused?.isConnected === true && document.activeElement !== focused) focused.focus({ preventScroll: true });
      focused = null;
    }, { defer: true }));
    // At the bottom the newest is last: a stack taller than its room scrolls to show it as it comes.
    createEffect(on(() => [fromBottom(), toasts.list.at(-1)?.id] as const, ([bottom]) => {
      if (bottom) el.scrollTop = el.scrollHeight;
    }));
    // Hidden under the bell, the stack had no span to find the composer under it: measured again as it shows.
    createEffect(on(bellOpen, applyToastPlace, { defer: true }));
    const settle = (e: MouseEvent) => {
      const toast = e.target instanceof Element ? e.target.closest<HTMLElement>("[data-toast]") : null;
      if (toast !== null && justMoved(Number(toast.dataset.toast), e)) {
        e.preventDefault();
        e.stopPropagation();
      }
    };
    // Before the toast's own handlers, which the press must not reach.
    el.addEventListener("click", settle, true);
    onCleanup(() => { el.removeEventListener("click", settle, true); });
  };
  return (
    // Each toast is its own live region (a status, or the shell's alert), so none is read twice.
    <section
      ref={stack}
      class={STACK}
      aria-label={nt("toast.region")}
      data-toasts=""
      data-side={sideOf(position())}
      data-edge={atBottom(position()) ? "bottom" : "top"}
      hidden={bellOpen()}
    >
      <For each={shown()}>
        {(t) => (
          <Switch>
            <Match when={t.kind === "bell" ? t : null}>{(b) => <BellToastItem id={b().id} toast={b().bell} />}</Match>
            <Match when={t.kind === "view" ? t : null}>{(v) => <ViewToastItem id={v().id} view={v().view} />}</Match>
            <Match when={t.kind === "app" ? t : null}>{(a) => <AppToastItem id={a().id} app={a().app} />}</Match>
          </Switch>
        )}
      </For>
    </section>
  );
}
