// The bell in the top bar (row 190; mockup generic/notifications.html): the unread count in the
// accent, red while an unread needs-you still waits (the server's count), "99+" past 99; a moon while Do not disturb
// holds. It opens a dropdown under it (a sheet the bar's width on a phone): the head with Mark all
// read and Close (its right-click menu: Mark all read, Delete all), the list (BellList.tsx), and a
// foot with Delete all (the workspace picker's entries, for good, no confirmation) and a link to
// Settings › Notifications. Escape or a press outside closes it and gives focus back
// to the bell.
//
// No slot: the bell is the record of what Papote raised (a needs-you is a trust surface, wiki: UI
// component guidelines, rule 2); a plugin reaches it through a `notice` or an agent's `notify`.

import { Show } from "solid-js";
import { ALL_WORKSPACES, BELL_FILTERS, NO_WORKSPACE, badgeText, type BellFilter } from "../../state/bellRows";
import { keptRead, keptSignal } from "../../state/kept";
import { clearScopeOf, clearable } from "../../state/bellScope";
import { workspaces } from "../../state/client";
import { nt, ntCount } from "../../state/notificationStrings";
import { bell, bellOpen as open, deleteAll, dndUntilNow, setBellOpen as setOpen } from "../../state/notifications";
import { followLink, settingsHref } from "../../state/router";
import { Button, ButtonLink, Glyph, IconButton } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { focusFirst, useOverlay } from "../lib/overlay";
import { BellList } from "./BellList";
import { bellHeadEntries } from "./frameMenus";
import { BELL_ANCHOR, BELL_BADGE, BELL_BUTTON, BELL_MOON, BELL_WRAP, POP, POP_BODY, POP_FOOT, POP_HEAD } from "./bellLook";

// The chip and the workspace picked are lasting choices of this machine.
const [keptFilter, setKeptFilter] = keptSignal<BellFilter>("frame.bell.filter", "all", keptRead.oneOf(BELL_FILTERS));
const [keptWs, setKeptWs] = keptSignal("frame.bell.workspace", ALL_WORKSPACES, keptRead.text(200));

export function Bell(props: { workspace: string | null }) {
  const filter = keptFilter;
  const setFilter = setKeptFilter;
  /** The workspace picked, kept; one no longer in the list, once it is read, is every workspace. */
  const ws = () => {
    const w = keptWs();
    if (w === ALL_WORKSPACES || w === NO_WORKSPACE || workspaces.status !== "ready") return w;
    return workspaces.list.some((s) => s.slug === w) ? w : ALL_WORKSPACES;
  };
  const setWs = setKeptWs;
  let button: HTMLButtonElement | undefined;
  let panel: HTMLElement | undefined;

  useOverlay({
    open,
    panel: () => panel,
    anchor: () => button,
    close: () => setOpen(false),
    focusIn: focusFirst,
  });

  const unread = () => bell.state.unread;
  const need = () => bell.state.needsYou;
  const badge = () => badgeText(unread());
  const dnd = () => dndUntilNow() !== null;
  const label = () => {
    const base = unread() === 0 ? nt("bell.label") : ntCount("bell.label.unread", unread());
    const withNeed = need() === 0 ? base : ntCount("bell.label.need", need(), { unread: base });
    return dnd() ? nt("bell.label.dnd", { label: withNeed }) : withNeed;
  };
  const settings = () => settingsHref("papote/notifications", props.workspace);
  const markAll = () => {
    const w = ws();
    void bell.markAllRead(w === ALL_WORKSPACES || w === NO_WORKSPACE ? null : w);
  };
  /** Delete all follows the workspace picker, never the chips; "Outside any workspace" takes only those. */
  const scope = () => clearScopeOf(ws());
  const deletable = () => clearable(bell.state, scope());
  const deleteAllNow = () => { deleteAll(scope()); };
  /** What Delete all clears, named: its tooltip and accessible description. */
  const deleteTitle = () => {
    const s = scope();
    if (s.kind === "all") return nt("bell.deleteAll.all");
    if (s.kind === "outside") return nt("bell.deleteAll.outside");
    const name = workspaces.list.find((w) => w.slug === s.workspace)?.name ?? s.workspace;
    return nt("bell.deleteAll.workspace", { workspace: name });
  };
  /** Unread entries the workspace filter keeps: Mark all read is for those. */
  const unreadHere = () => {
    const w = ws();
    if (w === ALL_WORKSPACES) return unread();
    return bell.state.entries.filter((e) => !e.read && (w === NO_WORKSPACE ? e.workspace === undefined : e.workspace === w)).length;
  };

  return (
    <div class={BELL_WRAP}>
      {/* The button with its badge and moon, placed on it; the dropdown is placed on the wrapper. */}
      <span class={BELL_ANCHOR}>
      <IconButton
        ref={button}
        icon="bell"
        label={label()}
        class={BELL_BUTTON}
        id="bell"
        aria-haspopup="dialog"
        aria-expanded={open()}
        aria-controls="notif-pop"
        data-action="open-bell"
        data-unread={unread()}
        onPress={() => setOpen(!open())}
      />
      <Show when={badge()}>
        {(text) => <span class={need() > 0 ? BELL_BADGE.need : BELL_BADGE.run} aria-hidden="true" data-part="bell-badge">{text()}</span>}
      </Show>
      <Show when={dnd()}>
        <span class={BELL_MOON} aria-hidden="true" data-part="bell-moon"><Glyph name="moon" /></span>
      </Show>
      </span>
      <Show when={open()}>
        <section ref={panel} class={POP} id="notif-pop" role="dialog" aria-label={nt("bell.title")} data-overlay="" data-press-zone="">
          <div class={POP_HEAD} ref={(el) => { contextMenu(el, () => bellHeadEntries({ unread: unreadHere(), deletable: deletable() }, { markAll, deleteAll: deleteAllNow })); }}>
            <h3>{nt("bell.title")}</h3>
            <span class="flex-1" />
            <Button emphasis="low" disabled={unreadHere() === 0} data-action="bell-mark-all" onPress={markAll}>
              {nt("bell.markAll")}
            </Button>
            <IconButton icon="x" label={nt("bell.close")} data-action="bell-close" onPress={() => setOpen(false)} />
          </div>
          <div class={POP_BODY}>
            <BellList filter={filter()} onFilter={setFilter} workspace={ws()} onWorkspace={setWs} onDone={() => setOpen(false)} />
          </div>
          <div class={POP_FOOT}>
            {/* Away from Mark all read, opposite the settings link. Disabled while focused, it keeps the focus (heldDisabled.ts). */}
            <Button emphasis="low" icon="trash-2" disabled={!deletable()} title={deleteTitle()} data-action="bell-delete-all" onPress={deleteAllNow}>
              {nt("bell.deleteAll")}
            </Button>
            <span class="flex-1" />
            <ButtonLink
              href={settings()}
              emphasis="low"
              data-action="bell-settings"
              onPress={(e) => {
                setOpen(false);
                followLink(e, settings());
              }}
            >
              {nt("bell.settings")}
            </ButtonLink>
          </div>
        </section>
      </Show>
    </div>
  );
}
