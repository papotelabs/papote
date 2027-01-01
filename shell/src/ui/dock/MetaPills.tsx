// A conversation's pills: one for each item a plugin attached (`meta`, such as a pull request's
// `#123`), after its tags on a line of their own in a list row, coloured by the item's `state`
// (open green, merged purple, closed or failed red, draft and any other neutral). A row draws at
// most three, then "+N" naming the rest in its tooltip; a long label ends in an ellipsis. The
// tooltip is the item's title, else its label and state.
//
// A click on a pill with an address opens it (`openExternal`: the Browser tab when the workspace on
// screen has it, the system browser otherwise or on a Ctrl/Cmd or Shift click) and is the pill's
// alone: it neither selects nor opens the row, and the keyboard reaches the pill (Tab, Enter). A
// pill with actions but no address is a menu button: a click, Enter or Space opens its menu, and
// is the pill's alone too. A pill with neither is only text: a click on it falls through to the
// row. A right-click, the Menu key or Shift+F10 offers Open in browser, Copy link, then the
// plugin's own actions (metaMenu.ts); the pill's menu is the innermost, so it replaces the row's
// (contextMenu.ts, SelectList), and a pill with nothing to offer leaves the row's menu to answer.

import type { Conversation } from "@bindings/Conversation";
import type { MetaItem } from "@bindings/MetaItem";
import { For, Show } from "solid-js";
import { cmt } from "../../state/conversationMetaStrings";
import { META_SHOWN, metaCommand, metaName, metaSplit, metaTone, metaTooltip, runMetaAction, type MetaTone } from "../../state/conversationMeta";
import { openExternal, wantsSystemBrowser } from "../../state/external";
import { usePlugins } from "../../state/plugins";
import { contextMenu } from "../lib/contextMenu";
import { openMenuFor } from "../lib/contextMenuListener";
import { TAG_PILL } from "../lib/look";
import { cx } from "../lib/native";
import { copyText } from "../lib/textMenu";
import { metaEntries } from "./metaMenu";

/** A pill: a thin border in its tone, one line of the meta text's size, at most 8rem wide and never wider than its line. */
const PILL = cx(TAG_PILL, "box-border max-inline-[min(8rem,100%)] block-[1.25rem] border px-[0.45rem] align-middle font-normal");
const PILL_TONE: Record<MetaTone, string> = {
  ok: "border-ok-border bg-ok-bg text-ok-text",
  accent: "border-accent-line bg-accent-soft text-accent-text",
  bad: "border-bad-border bg-bad-bg text-bad-text",
  neutral: "border-border bg-surface-2 text-muted",
};
/** A pill that does something on a click: a link or a menu button. */
const PILL_PRESS = "cursor-pointer hover:brightness-95";

const hasUrl = (item: MetaItem): item is MetaItem & { url: string } => item.url !== undefined && item.url !== "";
const hasActions = (item: MetaItem): boolean => (item.actions?.length ?? 0) > 0;
/** What a pill is: a link (an address), a menu button (actions only), or text. */
const pillRole = (item: MetaItem): "link" | "button" | "note" => (hasUrl(item) ? "link" : hasActions(item) ? "button" : "note");

/** Opens the menu `el` declared, below it, as the Menu key would (the shell's listener draws it). */
function openPillMenu(el: HTMLElement, via: "mouse" | "key"): void {
  const r = el.getBoundingClientRect();
  openMenuFor(el, via, { x: r.left, y: r.bottom });
}

/** The pills of `conversation.meta`; nothing without items (and then no plugin is listened to). */
export function MetaPills(props: { conversation: Pick<Conversation, "id" | "workspace" | "meta">; class?: string }) {
  return (
    <Show when={(props.conversation.meta?.length ?? 0) > 0}>
      <Pills workspace={props.conversation.workspace} items={props.conversation.meta ?? []} class={props.class} />
    </Show>
  );
}

function Pills(props: { workspace: string | null; items: readonly MetaItem[]; class?: string }) {
  // The plugins of the conversation's own workspace: an action is a command of one of them.
  const plugins = usePlugins(() => props.workspace);
  const split = () => metaSplit(props.items, META_SHOWN);
  /** The command an action names, from the plugins of now (read as the menu opens and as an entry runs). */
  const commandOf = (item: MetaItem, name: string) => {
    const workspace = props.workspace;
    return workspace === null ? null : metaCommand(plugins().data, workspace, item, name);
  };
  const menuOf = (item: MetaItem) =>
    metaEntries(item, {
      open: (url) => { void openExternal(url, { http: true }); },
      copy: (url) => { void copyText(url); },
      offered: (name) => commandOf(item, name) !== null,
      run: (name) => {
        const workspace = props.workspace;
        if (workspace !== null) runMetaAction(workspace, commandOf(item, name), item);
      },
    });
  /**
   * A click, a double click or Enter on a link pill, or Space too on a menu button: the pill's
   * alone. A link opens its address; a menu button opens its menu.
   */
  const press = (e: (MouseEvent | KeyboardEvent) & { currentTarget: HTMLElement }, item: MetaItem) => {
    const role = pillRole(item);
    if (role === "note") return;
    if (e instanceof KeyboardEvent) {
      if (e.key !== "Enter" && (role === "link" || e.key !== " ")) return;
      e.preventDefault();
    }
    e.stopPropagation();
    if (e.type === "dblclick") return;
    // A Ctrl/Cmd or Shift click: the system browser, past the Browser tab.
    if (hasUrl(item)) void openExternal(item.url, e instanceof MouseEvent && wantsSystemBrowser(e) ? { http: true, system: true } : { http: true });
    else openPillMenu(e.currentTarget, e instanceof KeyboardEvent ? "key" : "mouse");
  };
  return (
    <span class={props.class} data-meta="" role="group" aria-label={cmt("pill.group")}>
      <For each={split().shown}>
        {(item) => (
          <span
            class={cx(PILL, PILL_TONE[metaTone(item.state)], pillRole(item) !== "note" && PILL_PRESS)}
            data-meta-item={item.key}
            data-kind={item.kind}
            data-state={item.state}
            title={metaTooltip(item)}
            aria-label={metaName(item)}
            role={pillRole(item)}
            aria-haspopup={pillRole(item) === "button" ? "menu" : undefined}
            tabIndex={pillRole(item) === "note" ? undefined : 0}
            onClick={(e) => { press(e, item); }}
            onDblClick={(e) => { press(e, item); }}
            onKeyDown={(e) => { press(e, item); }}
            ref={(el) => {
              // Only a pill with something to offer takes the right-click, and the Menu key, from its row (SelectList's inOwnMenu).
              if (pillRole(item) !== "note") contextMenu(el, () => menuOf(item));
            }}
          >
            <span class="min-inline-0 truncate">{item.label}</span>
          </span>
        )}
      </For>
      <Show when={split().rest.length > 0}>
        <span
          class={cx(PILL, PILL_TONE.neutral)}
          data-meta-more=""
          title={cmt("pill.moreTip", { count: split().rest.length, labels: split().rest.map((i) => i.label).join(", ") })}
        >
          {cmt("pill.more", { count: split().rest.length })}
        </span>
      </Show>
    </span>
  );
}
