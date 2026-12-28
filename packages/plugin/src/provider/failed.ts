// A provider view's read that failed, the way every plugin view tells one (wiki: UX guidelines ›
// Interaction › Failures in plugin views): a danger toast with the backend's words and Retry,
// through a `ReadTeller` per place (so a redraw or a read again by itself does not tell the same
// failure twice, and Retry or Refresh tells it again), and in the place a muted "X not loaded"
// with Retry. Never drawn as an error state in the layout.
//
// A read the sandbox refused because the plugin may not reach the host (`sandboxRefusal`) is no
// failure to raise: unless the person asked for it (Retry, Refresh), no toast; in its place, muted,
// what is not allowed and where to allow it, with Retry. A secret with no value or a locked store
// is no such refusal, and is told as any failure.

import { sandboxRefusal, type SandboxRefusal } from "../sandboxRefusal.js";
import { ReadTeller, el, notLoaded, richText, type Child, type ElementNode, type RetryAction } from "../view/index.js";
import type { Source } from "./draw.js";
import { grantsLink, providerLink } from "./layout.js";
import { sharedWord } from "./shared.js";

/** Where a failed read is told and drawn. */
export interface FailedPlace {
  /** The failure's toast id; a place's own, so its next failure replaces its toast. */
  id: string;
  /** What is missing, in the muted line: "Service status not loaded". The shared "Not loaded" when left out. */
  what?: string;
  /** What Retry runs: the place's read again. Left out, what `startTab` or `startPanel` reads (`readAgain`). */
  retry?: () => void;
  /** The view's locale, for the shared words; `en` when left out. */
  locale?: string;
  /** The plugin's id, for the link to its settings when the sandbox refused a host; left out, the one `setFailedPlugin` registered. */
  plugin?: string;
  /** The plugin's name as the person reads it ("Codex"), with `plugin`. */
  pluginName?: string;
}

/** The teller of each place by id, and whether the person asked for its next read (Retry, Refresh). */
const places = new Map<string, { teller: ReadTeller; asked: boolean }>();
/** The view's read of everything again, as `startTab` or `startPanel` registered it. */
let again: (() => void) | null = null;
/** The view's own plugin, as `startTab` or `startPanel` registered it. */
let owner: { id: string; name: string } | null = null;

/** Registers what Retry runs for a place that names no read of its own; `startTab` and `startPanel` call it. */
export function setReadAgain(read: (() => void) | null): void {
  again = read;
}

/** Registers the view's plugin (its id and name), for a place that names none; `startTab` and `startPanel` call it. */
export function setFailedPlugin(plugin: { id: string; name: string } | null): void {
  owner = plugin;
}

/**
 * The view's plugin for `setFailedPlugin`: its id from `init.plugin`, else `h.name`; its name
 * `h.title`, else `h.name` with a capital ("codex": "Codex").
 */
export function viewPlugin(h: { name: string; title?: string }, initPlugin?: string): { id: string; name: string } {
  const id = initPlugin !== undefined && initPlugin !== "" ? initPlugin : h.name;
  return { id, name: h.title ?? `${h.name.charAt(0).toUpperCase()}${h.name.slice(1)}` };
}

/** The person asked for every read again (Refresh): the next failure of each place is told even if it is the same. */
export function askedAgain(): void {
  for (const p of places.values()) p.asked = true;
}

function placeOf(id: string) {
  let p = places.get(id);
  if (!p) {
    p = { teller: new ReadTeller(id), asked: false };
    places.set(id, p);
  }
  return p;
}

/**
 * Tells how the read of `place` ended: `failure` is its toast's text, null when it worked. A
 * failure is told once, until it changes or the person asks again. A host the sandbox refused
 * (`sandboxRefusal` of `reason`, the backend's words, else of `failure`) is told only when the
 * person asked; the place explains it (`notLoadedPart`).
 */
export function tellRead(place: FailedPlace, failure: string | null, reason?: string): void {
  const p = placeOf(place.id);
  const quiet = failure !== null && !p.asked && sandboxRefusal(reason ?? failure) !== null;
  // Not told: its next failure, the same refusal after a Retry included, is a new one.
  p.teller.end(quiet ? null : failure, p.asked, retryAction(place));
  p.asked = false;
}

/** Retry of `place`, in the shared words: its read again, its next failure told even if the same. */
export function retryAction(place: FailedPlace): RetryAction {
  return {
    label: sharedWord(place.locale ?? "en", "retry"),
    run: () => {
      placeOf(place.id).asked = true;
      (place.retry ?? again ?? (() => undefined))();
    },
  };
}

/** The plugin a place names, else the registered one; null when neither is known. */
function pluginOf(place: FailedPlace): { id: string; name: string } | null {
  if (place.plugin !== undefined && place.plugin !== "") return { id: place.plugin, name: place.pluginName ?? place.plugin };
  return owner;
}

/**
 * What the sandbox refused, in plain words: the plugin may not reach the host, and where to allow
 * it (Grant again, or Unblock then Grant again, under What it may touch on its settings page,
 * linked). Without the plugin's id, the same sentence without the link.
 */
export function refusedWords(place: FailedPlace, refusal: SandboxRefusal): Child[] {
  const locale = place.locale ?? "en";
  const blocked = refusal.cause === "blocked";
  const plugin = pluginOf(place);
  if (!plugin) return richText(sharedWord(locale, blocked ? "refused.blockedPlain" : "refused.notGrantedPlain"), { host: refusal.host });
  return richText(sharedWord(locale, blocked ? "refused.blocked" : "refused.notGranted"), {
    plugin: plugin.name,
    host: refusal.host,
    settings: () => providerLink(grantsLink(plugin.id), sharedWord(locale, "pluginSettings", { plugin: plugin.name })),
  });
}

function retryButton(retry: RetryAction): ElementNode {
  return el("ui-button", { size: "small", emphasis: "low", icon: "refresh-cw" }, [retry.label], { press: retry.run });
}

/** The place of a read the sandbox refused: what to do, muted, no danger tone, with Retry. */
export function refusedPart(place: FailedPlace, refusal: SandboxRefusal): ElementNode {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", { emphasis: "low", size: "small" }, refusedWords(place, refusal)),
    el("ui-row", {}, [retryButton(retryAction(place))]),
  ]);
}

/**
 * The place of a read that failed: what is missing, muted, with Retry; when `reason` (the
 * backend's words) tells a host the sandbox refused, what to do instead (`refusedPart`).
 */
export function notLoadedPart(place: FailedPlace, reason?: string): ElementNode {
  const refusal = reason === undefined ? null : sandboxRefusal(reason);
  if (refusal) return refusedPart(place, refusal);
  return notLoaded(place.what ?? sharedWord(place.locale ?? "en", "notLoaded"), retryAction(place));
}

/**
 * A source drawn in its place: `loading` while it is read, `ok`'s node once read, and, when the
 * read failed, the toast (`failed(reason)`, told by `tellRead`) and the muted "not loaded" in its
 * place; a host the sandbox refused, as `tellRead` and `notLoadedPart` say.
 */
export function sourcePart<T>(source: Source<T>, place: FailedPlace, o: { loading: () => ElementNode; ok: (v: T) => ElementNode; failed: (reason: string) => string }): ElementNode {
  if (source.state === "loading") return o.loading();
  if (source.state === "ok") {
    tellRead(place, null);
    return o.ok(source.value);
  }
  tellRead(place, o.failed(source.reason), source.reason);
  return notLoadedPart(place, source.reason);
}
