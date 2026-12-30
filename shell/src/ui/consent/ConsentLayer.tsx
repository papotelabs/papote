// The consent layer: while plugin code shares the window (consentMode.ts), the open conversation's
// consent cards that still wait, and its secret cards, are drawn here rather than in the transcript
// (wiki: Plugin sandbox › The line). Mounted once at the end of App, outside every view a plugin may
// replace.
//
// Its host element is made when this module is evaluated, at boot, before any plugin code runs,
// with the `attachShadow` taken then and a closed root: plugin code finds the host in the page but
// not what it holds. The host is shown in the top layer (a manual popover), with inline
// `!important` styles that no style sheet of a plugin outranks; an observer puts it back when it is
// removed and undoes a change of its attributes, and it is shown again when it leaves the top layer.
// The root carries copies of the app's own style sheets, never a plugin's. Presses on its cards are
// checked by consentGuard.ts before any card hears them. The host's `data-papote-consent` makes it a
// press zone (api/trustedInput.ts): the window sees a press in the closed root as one on the host,
// and a card's answer is sent only after a press in a zone. It is watched and put back too.
//
// Solid delegates events such as `click` to the document, which sees a press inside a closed root
// as a press on the host: the root gets its own delegation, so the cards' handlers run as anywhere.

import type { Card } from "@bindings/Card";
import { For, Show, createEffect, createMemo, createSignal, createUniqueId, onCleanup } from "solid-js";
import { DelegatedEvents, Portal, delegateEvents } from "solid-js/web";
import { nativeAddEventListener, nativeAttachShadow } from "../../api/guard";
import { agentsOf } from "../../state/choices";
import { useConversation, workspaces } from "../../state/client";
import { timeline } from "../../state/format";
import { agentLabel } from "../../state/pame";
import { conversationParam } from "../../state/router";
import { AskerContext } from "../cards/askerContext";
import { CardView } from "../cards/CardView";
import { PRESS_REFUSED, guardPresses, nativePressDeps, type PressDeps } from "./consentGuard";
import { consentLayerOn, waitsInLayer } from "./consentMode";

/* eslint-disable @typescript-eslint/unbound-method -- each is called with `call` on the host. */
const showPopover = typeof HTMLElement !== "undefined" && typeof HTMLElement.prototype.showPopover === "function" ? HTMLElement.prototype.showPopover : null;
const hidePopover = typeof HTMLElement !== "undefined" && typeof HTMLElement.prototype.hidePopover === "function" ? HTMLElement.prototype.hidePopover : null;
/* eslint-enable @typescript-eslint/unbound-method */
const Observer = typeof MutationObserver === "undefined" ? null : MutationObserver;

/** The host's geometry and visibility, each `!important`: a plugin's style sheet cannot outrank them. */
const SHOWN = [
  "position: fixed",
  "inset: auto 1rem 1rem auto",
  "inline-size: min(28rem, calc(100vw - 2rem))",
  "max-block-size: min(70vh, 40rem)",
  "overflow: auto",
  "display: block",
  "visibility: visible",
  "opacity: 1",
  "z-index: 2147483647",
  "pointer-events: auto",
  "transform: none",
  "filter: none",
  "clip-path: none",
  "content-visibility: visible",
  "margin: 0",
  "padding: 0",
  "border: 0",
  "background: transparent",
  "color: inherit",
].map((d) => `${d} !important`).join("; ");
/** The host while nothing waits. */
const IDLE = "display: none !important";
/** The host's attributes that are watched: any change is undone. */
const WATCHED = ["style", "popover", "hidden", "inert", "class", "data-papote-consent"];

interface Layer {
  host: HTMLDivElement;
  root: ShadowRoot;
  /** Where the cards are drawn, inside the root. */
  mount: HTMLDivElement;
  /** The app's style sheets as last copied, to copy again only when they change. */
  copied: string;
}

/** Solid's delegation on the closed root; it only needs `addEventListener` and a property bag. */
function delegateTo(root: ShadowRoot): void {
  // The type says Document; Solid reads nothing else of it (solid-js/web delegateEvents).
  delegateEvents([...DelegatedEvents], root as unknown as Document);
}

let layer: Layer | null = null;

/** The layer's host and closed root, made once. */
function theLayer(): Layer {
  if (layer) return layer;
  const host = document.createElement("div");
  host.dataset.papoteConsent = "";
  host.setAttribute("popover", "manual");
  host.setAttribute("style", IDLE);
  const root = nativeAttachShadow(host, { mode: "closed" });
  const mount = document.createElement("div");
  root.append(mount);
  delegateTo(root);
  layer = { host, root, mount, copied: "" };
  return layer;
}

// Made at boot, with the functions taken then.
if (typeof document !== "undefined" && typeof Element !== "undefined") theLayer();

/**
 * The text of the app's own style sheets, in order: a same-origin `<link>`, or a `<style>` Vite
 * made in development (`data-vite-dev-id`). Never a plugin's (`data-plugin-style`), nor a style
 * element plugin code added without the mark. A sheet that cannot be read is left out.
 */
export function appSheetTexts(doc: Document): string[] {
  const texts: string[] = [];
  for (const sheet of Array.from(doc.styleSheets)) {
    const owner = sheet.ownerNode;
    if (!(owner instanceof HTMLElement) || "pluginStyle" in owner.dataset) continue;
    if (owner instanceof HTMLLinkElement) {
      if (new URL(owner.href, doc.baseURI).origin !== new URL(doc.baseURI).origin) continue;
    } else if (!(owner instanceof HTMLStyleElement && "viteDevId" in owner.dataset)) {
      continue;
    }
    try {
      texts.push(Array.from(sheet.cssRules, (rule) => rule.cssText).join("\n"));
    } catch {
      // A sheet whose rules cannot be read (not loaded yet): the next change copies it.
    }
  }
  return texts;
}

/** Whether this browser adopts constructed style sheets. */
function adopts(root: ShadowRoot): boolean {
  return typeof CSSStyleSheet === "function" && "replaceSync" in CSSStyleSheet.prototype && "adoptedStyleSheets" in root;
}

/** Gives the root a copy of the app's style sheets, when they changed since the last copy. */
function copySheets(l: Layer): void {
  const texts = appSheetTexts(document);
  const joined = texts.join("\n/* next sheet */\n");
  if (joined === l.copied) return;
  l.copied = joined;
  if (adopts(l.root)) {
    l.root.adoptedStyleSheets = texts.map((text) => {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(text);
      return sheet;
    });
    return;
  }
  // No constructed sheets (an old engine, a test's DOM): style elements in the root instead.
  for (const old of Array.from(l.root.querySelectorAll("style[data-consent-style]"))) old.remove();
  for (const text of texts) {
    const style = document.createElement("style");
    style.dataset.consentStyle = "";
    style.textContent = text;
    l.root.insertBefore(style, l.mount);
  }
}

/** Whether the host is in the top layer now. */
function popoverOpen(host: HTMLElement): boolean {
  try {
    return host.matches(":popover-open");
  } catch {
    return false;
  }
}

/**
 * Keeps the host as the layer wants it, until the returned function stops it: in the page, with
 * its own attributes, and in the top layer while `wanted`.
 */
function keepHost(l: Layer, wanted: () => boolean): { enforce: () => void; stop: () => void } {
  const { host } = l;
  const enforce = () => {
    if (host.parentNode !== document.body) document.body.append(host);
    const style = wanted() ? SHOWN : IDLE;
    if (host.getAttribute("style") !== style) host.setAttribute("style", style);
    if (host.getAttribute("popover") !== "manual") host.setAttribute("popover", "manual");
    if (host.getAttribute("data-papote-consent") !== "") host.setAttribute("data-papote-consent", "");
    for (const name of ["hidden", "inert", "class"]) if (host.hasAttribute(name)) host.removeAttribute(name);
    const open = popoverOpen(host);
    try {
      if (wanted() && !open) showPopover?.call(host);
      else if (!wanted() && open) hidePopover?.call(host);
    } catch (err) {
      console.error("Papote's consent panel could not be shown in the top layer:", err);
    }
  };
  const done = new AbortController();
  nativeAddEventListener(host, "toggle", enforce, { signal: done.signal });
  const watch = Observer ? new Observer(enforce) : null;
  watch?.observe(document.documentElement, { childList: true, subtree: true });
  watch?.observe(host, { attributes: true, attributeFilter: WATCHED });
  // Vite adds and replaces style elements in development: the copy follows the app's own.
  const sheets = Observer ? new Observer(() => { copySheets(l); }) : null;
  sheets?.observe(document.head, { childList: true, subtree: true, characterData: true });
  copySheets(l);
  enforce();
  return {
    enforce,
    stop: () => {
      done.abort();
      watch?.disconnect();
      sheets?.disconnect();
      if (popoverOpen(host)) hidePopover?.call(host);
      host.remove();
    },
  };
}

/**
 * The consent panel. `guard` replaces checks of a press (a test, whose DOM has no layout and whose
 * events are never trusted); `probe` receives the closed root (a test reads what is drawn there).
 */
export function ConsentLayer(props: { guard?: Partial<PressDeps>; probe?: (root: ShadowRoot) => void }) {
  const l = theLayer();
  const open = () => (consentLayerOn() ? conversationParam() : null);
  const topic = useConversation(open);
  const snapshot = () => (consentLayerOn() ? topic().data : undefined);
  const cards = createMemo((): Card[] => {
    const s = snapshot();
    if (s === undefined) return [];
    return timeline([], Object.keys(s.cards))
      .map((key) => s.cards[key.slice(2)])
      .filter((c): c is Card => c !== undefined && waitsInLayer(c));
  });
  const wanted = () => cards().length > 0;
  const conversation = () => snapshot()?.conversation;
  const workspace = () => conversation()?.workspace ?? null;
  const settings = () => workspaces.list.find((w) => w.slug === workspace())?.settings ?? null;
  const asker = () => {
    const c = conversation();
    return c ? agentLabel(c.agent, agentsOf(c.workspace)) : null;
  };

  // The cards whose last press was refused, each saying so until a press of it is taken.
  const [refused, setRefused] = createSignal<ReadonlySet<string>>(new Set());
  const presses = new AbortController();
  // eslint-disable-next-line solid/reactivity -- read at each press, from the root's listener, as an onClick is
  guardPresses(l.root, () => ({ ...nativePressDeps(l.host, l.root), ...props.guard }), {
    refused: (card) => setRefused((s) => new Set(s).add(card)),
    taken: (card) => setRefused((s) => {
      if (!s.has(card)) return s;
      const next = new Set(s);
      next.delete(card);
      return next;
    }),
  }, presses.signal);

  // eslint-disable-next-line solid/reactivity -- read by the observers' callbacks, and followed by the effect below
  const kept = keepHost(l, wanted);
  createEffect(() => {
    wanted();
    kept.enforce();
  });
  onCleanup(() => {
    presses.abort();
    kept.stop();
  });
  // eslint-disable-next-line solid/reactivity -- a test's probe, handed the root once
  props.probe?.(l.root);

  const headId = `consent-${createUniqueId()}`;
  return (
    <Portal mount={l.mount}>
      <Show when={wanted()}>
        <section
          aria-labelledby={headId}
          class="flex flex-col gap-3 rounded-lg border border-border bg-surface p-3 text-sm shadow-card"
          data-consent-panel=""
        >
          <header class="flex flex-col gap-0.5">
            <h2 id={headId} class="m-0 text-base font-semibold">Papote is asking</h2>
            <p class="m-0 text-xs text-muted">Drawn by Papote, not by a plugin.</p>
          </header>
          <AskerContext.Provider value={asker}>
            <For each={cards()}>
              {(card) => (
                <div class="flex flex-col gap-1" data-consent-card={card.id}>
                  <CardView card={card} settings={settings()} workspace={workspace()} turns={snapshot()?.turns} inLayer />
                  <p class="m-0 text-xs text-bad-text" aria-live="polite" data-consent-refused={refused().has(card.id) ? "" : undefined}>
                    {refused().has(card.id) ? PRESS_REFUSED : ""}
                  </p>
                </div>
              )}
            </For>
          </AskerContext.Provider>
        </section>
      </Show>
    </Portal>
  );
}
