// One entry of the bell, and the words it shares with its toast (mockup generic/notifications.html):
// the face of its kind, the title in bold and its text, "workspace · conversation (or plugin) ·
// time", how its card settled on a needs-you ("✓ Answered: Yes, soy milk"), its button, an x that
// removes it, a dot while unread. Older entries of the same conversation that day fold
// under it ("+ 2 earlier from this conversation"), each with its own x. The row itself is pressed
// to open its conversation (or a notice's Activity), which removes it too: a button stretched over
// it, with the entry's words as its description; the buttons in it (a notify's own, the fold, the
// x) are pressed for themselves. The x opens nothing and leaves the dropdown open; the focus goes
// on to a neighbour (bellFocus.ts). Its right-click menu: entryMenu below.

import type { NotificationKind } from "@bindings/NotificationKind";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationSettled } from "@bindings/NotificationSettled";
import { For, Match, Show, Switch } from "solid-js";
import { pluginNameIn } from "../../state/bellLinks";
import { knownConversation, workspaces } from "../../state/client";
import { formatWhen } from "../../state/format";
import { nt, ntCount } from "../../state/notificationStrings";
import { agentLabel } from "../../state/pame";
import { agentsOf } from "../../state/choices";
import { bell, dismissEntry, notificationClock, openEntry } from "../../state/notifications";
import { Button, Glyph, IconButton } from "../lib";
import { contextMenu, type MenuEntry } from "../lib/contextMenu";
import { NMAIN, NMETA } from "../look";
import { focusAfterRemoval, neighbourOf } from "./bellFocus";
import { EARLIER, ENTRY, ENTRY_ACTS, ENTRY_DOT, ENTRY_FOLD, ENTRY_HIT, ENTRY_SETTLED, ENTRY_TEXT, ENTRY_X, FACE_OF } from "./bellLook";
import { EntryActions } from "./EntryActions";
import { bellEntryEntries, rowLabelOf, rowOpenOf } from "./frameMenus";

/** The face's sign, readable without colour (the conversation states' ⏸ and ↩). */
export function KindSign(props: { kind: NotificationKind }) {
  return (
    <Switch>
      <Match when={props.kind === "needs-you"}>⏸</Match>
      <Match when={props.kind === "turn-finished"}>↩</Match>
      <Match when={props.kind === "notice"}><Glyph name="puzzle" /></Match>
      <Match when={props.kind === "notify"}><Glyph name="bell" /></Match>
      <Match when={props.kind === "plugin-updated"}><Glyph name="refresh-cw" /></Match>
    </Switch>
  );
}

/** "Diet plan", or "Outside any workspace". */
function whereOf(n: NotificationParams): string {
  if (n.workspace === undefined) return nt("entry.outside");
  return workspaces.list.find((w) => w.slug === n.workspace)?.name ?? n.workspace;
}

/**
 * What the entry comes from, after its workspace: a notice's plugin; a notify's conversation; a
 * turn's agent (its title is already the conversation's, as the mockup draws it). Only what a list
 * the shell holds knows: nothing is fetched for it.
 */
export function sourceOf(n: NotificationParams): string | null {
  if (n.kind === "notice") {
    const plugin = n.refused?.plugin ?? n.programMissing?.plugin;
    return plugin === undefined ? null : pluginNameIn(workspaces.list, plugin, n.workspace);
  }
  if (n.conversation === undefined) return null;
  const c = knownConversation(n.conversation);
  if (c === undefined) return null;
  if (n.kind === "notify") return c.title || null;
  return agentLabel(c.agent, agentsOf(c.workspace));
}

/** The meta line: where, from what, when. */
export function EntryMeta(props: { entry: NotificationParams; when?: boolean; id?: string }) {
  const source = () => sourceOf(props.entry);
  const when = () => formatWhen(props.entry.at, notificationClock(), undefined, true);
  const text = () => {
    const where = whereOf(props.entry);
    const s = source();
    if (props.when === false) return s === null ? where : nt("entry.metaNoTime", { where, source: s });
    return s === null ? nt("entry.metaShort", { where, when: when() }) : nt("entry.meta", { where, source: s, when: when() });
  };
  return <span class={NMETA} id={props.id}>{text()}</span>;
}

/** The bold title with its kind's words on one line ("Diet plan needs you"), the body on the next: never joined. */
function EntryText(props: { entry: NotificationParams; class: string; id?: string }) {
  const tail = () => {
    const n = props.entry;
    if (n.kind === "needs-you") return ` ${nt(n.settled === undefined ? "entry.needs" : "entry.needed")}`;
    return n.kind === "turn-finished" ? nt("entry.turn") : "";
  };
  return (
    <p class={props.class} id={props.id}>
      <b>{props.entry.title}</b>
      {tail()}
      <Show when={props.entry.body}>{(body) => <span class="block" data-part="entry-body">{body()}</span>}</Show>
    </p>
  );
}

/** How a needs-you's card settled, in words: "✓ Answered: Yes, soy milk", "Declined", "Expired: …". */
function settledText(s: NotificationSettled): string {
  const summary = s.summary;
  switch (s.status) {
    case "answered":
      return summary === undefined ? nt("settled.answered") : nt("settled.answeredSummary", { summary });
    case "declined":
      return summary === undefined ? nt("settled.declined") : nt("settled.declinedSummary", { summary });
    default:
      return nt("settled.expired");
  }
}

/**
 * Removes the entry from the bell, the dropdown left open, and moves the focus from `from` (the
 * row, or its x) to the neighbour's x: decided before the removal, done once the rows are redrawn.
 */
function removeEntry(n: NotificationParams, from: Element, foldedNext: string | undefined): void {
  const root: ParentNode = from.closest("[data-overlay]") ?? from.ownerDocument;
  const next = neighbourOf(root, n.id, foldedNext);
  dismissEntry(n);
  focusAfterRemoval(root, next);
}

/** An entry's right-click menu: its opening (Open conversation, See Activity) | Mark read, Remove. */
function entryMenu(n: NotificationParams, row: Element, foldedNext: string | undefined, done: () => void): MenuEntry[] {
  return bellEntryEntries(n, {
    open: (href) => { openEntry(n, href); done(); },
    markRead: () => { void bell.markRead([n.id]); },
    dismiss: () => { removeEntry(n, row, foldedNext); },
  });
}

export interface BellEntryProps {
  entry: NotificationParams;
  /** Older entries of its conversation that day, folded under it; none for a folded one. */
  earlier?: readonly NotificationParams[];
  /** The fold is open: held by the list, so a row drawn anew (an entry removed) keeps it. */
  open?: boolean;
  onFold?: (open: boolean) => void;
  onDone: () => void;
}

export function BellEntry(props: BellEntryProps) {
  const open = () => props.open === true;
  const earlier = () => props.earlier ?? [];
  let row: HTMLDivElement | undefined;
  const foldId = () => `bell-earlier-${props.entry.id}`;
  const textId = () => `bell-text-${props.entry.id}`;
  const metaId = () => `bell-meta-${props.entry.id}`;
  const opening = () => rowOpenOf(props.entry);
  const openRow = (href: string) => {
    openEntry(props.entry, href);
    props.onDone();
  };
  return (
    <>
      <div
        ref={(el) => {
          row = el;
          contextMenu(el, () => entryMenu(props.entry, el, earlier()[0]?.id, props.onDone));
        }}
        class={ENTRY}
        data-entry={props.entry.id}
        data-kind={props.entry.kind}
        data-unread={props.entry.read ? undefined : ""}
        data-opens={opening()?.kind}
      >
        <Show when={opening()}>
          {(o) => (
            <Button
              emphasis="low"
              class={ENTRY_HIT}
              aria-label={rowLabelOf(o(), props.entry.title)}
              aria-describedby={`${textId()} ${metaId()}`}
              data-action="entry-row"
              onPress={() => { openRow(o().href); }}
            />
          )}
        </Show>
        <span class={FACE_OF[props.entry.kind]} aria-hidden="true"><KindSign kind={props.entry.kind} /></span>
        <div class={NMAIN}>
          <EntryText entry={props.entry} class={ENTRY_TEXT} id={textId()} />
          <EntryMeta entry={props.entry} id={metaId()} />
          <Show when={props.entry.settled}>
            {(s) => (
              <span class={s().status === "answered" ? ENTRY_SETTLED.answered : ENTRY_SETTLED.other} data-part="entry-settled" data-settled={s().status}>
                {settledText(s())}
              </span>
            )}
          </Show>
          <EntryActions entry={props.entry} class={ENTRY_ACTS} onDone={props.onDone} opens={false} />
          <Show when={earlier().length > 0}>
            <Button
              emphasis="low"
              tone="primary"
              class={ENTRY_FOLD}
              aria-expanded={open()}
              aria-controls={foldId()}
              data-action="entry-earlier"
              onPress={() => props.onFold?.(!open())}
            >
              {open() ? nt("bell.fewer") : ntCount("bell.earlier", earlier().length)}
            </Button>
          </Show>
        </div>
        <IconButton
          icon="x"
          size="small"
          class={ENTRY_X}
          label={nt("bell.dismissEntry", { title: props.entry.title })}
          title={nt("bell.dismiss")}
          data-action="entry-dismiss"
          onPress={(e) => { removeEntry(props.entry, row ?? e.currentTarget, earlier()[0]?.id); }}
        />
        <Show when={!props.entry.read}>
          <span class={ENTRY_DOT} aria-hidden="true" />
          <span class="sr-only">{nt("bell.unread")}</span>
        </Show>
      </div>
      <Show when={open()}>
        <div class={EARLIER} id={foldId()}>
          <For each={earlier()}>{(e) => <BellEntry entry={e} onDone={props.onDone} />}</For>
        </div>
      </Show>
    </>
  );
}
