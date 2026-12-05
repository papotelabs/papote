// One entry of the bell, and the words it shares with its toast (mockup generic/notifications.html):
// the face of its kind, the title in bold and its text, "workspace · conversation (or plugin) ·
// time", how its card settled on a needs-you ("✓ Answered: Yes, soy milk"), its button, a dot
// while unread. Older entries of the same conversation that day fold
// under it ("+ 2 earlier from this conversation"). The row itself is pressed to open its
// conversation (or a notice's Activity): a button stretched over it, with the entry's words as its
// description; the buttons in it (a notify's own, the fold) are pressed for themselves. Its
// right-click menu: entryMenu below.

import type { NotificationKind } from "@bindings/NotificationKind";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationSettled } from "@bindings/NotificationSettled";
import { For, Match, Show, Switch, createSignal } from "solid-js";
import { entryTime } from "../../state/bellRows";
import { knownConversation, workspaces } from "../../state/client";
import { nt, ntCount } from "../../state/notificationStrings";
import { agentLabel } from "../../state/pame";
import { bell, notificationClock, openEntry } from "../../state/notifications";
import { Button, Glyph } from "../lib";
import { contextMenu, type MenuEntry } from "../lib/contextMenu";
import { NMAIN, NMETA } from "../look";
import { EARLIER, ENTRY, ENTRY_ACTS, ENTRY_DOT, ENTRY_FOLD, ENTRY_HIT, ENTRY_SETTLED, ENTRY_TEXT, FACE_OF } from "./bellLook";
import { EntryActions } from "./EntryActions";
import { bellEntryEntries, rowOpenOf } from "./frameMenus";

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
export function whereOf(n: NotificationParams): string {
  if (n.workspace === undefined) return nt("entry.outside");
  return workspaces.list.find((w) => w.slug === n.workspace)?.name ?? n.workspace;
}

/**
 * What the entry comes from, after its workspace: a notice's plugin; a notify's conversation; a
 * turn's agent (its title is already the conversation's, as the mockup draws it). Only what a list
 * the shell holds knows: nothing is fetched for it.
 */
export function sourceOf(n: NotificationParams): string | null {
  if (n.kind === "notice") return n.refused ? nt("entry.plugin", { plugin: n.refused.plugin }) : null;
  if (n.conversation === undefined) return null;
  const c = knownConversation(n.conversation);
  if (c === undefined) return null;
  if (n.kind === "notify") return c.title || null;
  return agentLabel(c.agent, undefined);
}

/** The meta line: where, from what, when. */
export function EntryMeta(props: { entry: NotificationParams; when?: boolean; id?: string }) {
  const source = () => sourceOf(props.entry);
  const when = () => entryTime(props.entry.at, notificationClock());
  const text = () => {
    const where = whereOf(props.entry);
    const s = source();
    if (props.when === false) return s === null ? where : nt("entry.metaNoTime", { where, source: s });
    return s === null ? nt("entry.metaShort", { where, when: when() }) : nt("entry.meta", { where, source: s, when: when() });
  };
  return <span class={NMETA} id={props.id}>{text()}</span>;
}

/** The bold title and the words after it, as the bell writes them. */
export function EntryText(props: { entry: NotificationParams; class: string; id?: string }) {
  const rest = () => {
    const n = props.entry;
    const body = n.body;
    switch (n.kind) {
      case "needs-you":
        if (n.settled !== undefined) return { gap: true, text: body === undefined ? nt("entry.needed") : nt("entry.neededBody", { body }) };
        return { gap: true, text: body === undefined ? nt("entry.needs") : nt("entry.needsBody", { body }) };
      case "turn-finished":
        return { gap: false, text: body === undefined ? nt("entry.turn") : nt("entry.turnBody", { body }) };
      case "notice":
        return { gap: false, text: body === undefined ? "" : nt("entry.notice", { body }) };
      case "notify":
        return { gap: true, text: body ?? "" };
      case "plugin-updated":
        return { gap: true, text: body ?? "" };
    }
  };
  return (
    <p class={props.class} id={props.id}>
      <b>{props.entry.title}</b>
      {rest().gap ? " " : ""}
      {rest().text}
    </p>
  );
}

/** How a needs-you's card settled, in words: "✓ Answered: Yes, soy milk", "Declined", "Expired: …". */
export function settledText(s: NotificationSettled): string {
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

/** An entry's right-click menu: its opening (Open conversation, See Activity) | Mark read. */
function entryMenu(n: NotificationParams, done: () => void): MenuEntry[] {
  return bellEntryEntries(n, {
    open: (href) => { openEntry(n, href); done(); },
    markRead: () => { void bell.markRead([n.id]); },
  });
}

export function BellEntry(props: { entry: NotificationParams; earlier?: readonly NotificationParams[]; onDone: () => void }) {
  const [open, setOpen] = createSignal(false);
  const earlier = () => props.earlier ?? [];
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
        ref={(el) => { contextMenu(el, () => entryMenu(props.entry, props.onDone)); }}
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
              aria-label={nt(o().kind === "open" ? "row.open" : "row.activity", { title: props.entry.title })}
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
              onPress={() => setOpen(!open())}
            >
              {open() ? nt("bell.fewer") : ntCount("bell.earlier", earlier().length)}
            </Button>
          </Show>
        </div>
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
