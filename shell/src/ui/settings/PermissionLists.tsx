// The two lists of an owner's permissions (wiki: Permissions and approval levels › 8): **Granted**,
// each item with the sentence that says what it lets happen, its size, where it came from and, for a
// program, where it runs from, with **Block** and **Remove**; and **Blocked**, each with **Unblock**.
// A plugin's page ("What it may touch") draws them; what it does with a change is its own
// (`onChange`). Papote keeps no lists of its own: its approval levels answer for it.

import type { ItemsChange } from "@bindings/ItemsChange";
import type { PermissionRow } from "@bindings/PermissionRow";
import type { PermissionsView } from "@bindings/PermissionsView";
import { For, Show } from "solid-js";
import { levelName } from "../../state/levels";
import { originWords } from "../../state/permissionWords";
import { grantProgramAnchor } from "../../state/settingsAnchor";
import { Button } from "../lib";
import { PCHIP } from "../plugins/grantLook";
import { PL_BUTTONS, PL_HEAD, PL_LIST, PL_MAIN, PL_META, PL_ROW } from "./levelsLook";
import { InlineMarkdown } from "./InlineMarkdown";
import { SizeChip } from "./SizeChip";
import { ps, type PermissionKey } from "./permissionStrings";
import { RichText } from "./WithPart";

/** How an item is named: a secret by its title when it has one, anything else as written. */
type TitleOf = (item: string) => string | null;

/** The row's head: the item's title, or the item in mono, then its size; a titled item keeps the item as written under it. */
function ItemHead(props: { row: PermissionRow; title: string | null }) {
  return (
    <>
      <span class={PL_HEAD}>
        <Show when={props.title} fallback={<span class={PCHIP}>{props.row.item}</span>}>{(t) => <b title={props.row.item}>{t()}</b>}</Show>
        <SizeChip size={props.row.size} />
      </span>
      <Show when={props.title}><span class={PL_META}><span class={PCHIP}>{props.row.item}</span></span></Show>
    </>
  );
}

/** A list's sentence (`key`, with `{says}`), what the item lets happen drawn with its inline Markdown. */
function Says(props: { key: PermissionKey; row: PermissionRow; title: string | null; values?: Record<string, string> }) {
  const says = () => (props.title === null ? props.row.says : ps("lists.secretSays", { title: props.title }));
  return (
    <span class={PL_META}>
      <RichText text={ps(props.key)} parts={{ says: () => <InlineMarkdown text={says()} /> }} values={props.values} />
    </span>
  );
}

export function PermissionLists(props: {
  view: PermissionsView;
  busy: boolean;
  /** What the Granted list says when it is empty. */
  none: string;
  onChange: (change: ItemsChange) => void;
  /** A secret's title by its item; absent, every item is shown as written. */
  titleOf?: TitleOf;
}) {
  const titleOf: TitleOf = (item) => props.titleOf?.(item) ?? null;
  const named = (row: PermissionRow) => titleOf(row.item) ?? row.item;
  return (
    <div class="flex flex-col gap-3" data-part="permission-lists">
      <section class="flex flex-col gap-1" aria-labelledby="perm-granted-h" data-list="granted">
        <h3 class="m-0 text-sm font-semibold" id="perm-granted-h">{ps("lists.granted")}</h3>
        <Show when={props.view.granted.length > 0} fallback={<p class="m-0 text-xs text-muted" data-empty="granted">{props.none}</p>}>
          <ul class={PL_LIST} aria-labelledby="perm-granted-h">
            <For each={props.view.granted}>
              {(row) => <GrantedRow row={row} title={titleOf(row.item)} busy={props.busy} onChange={props.onChange} />}
            </For>
          </ul>
        </Show>
      </section>
      <Show when={(props.view.available?.length ?? 0) > 0}>
        <section class="flex flex-col gap-1" aria-labelledby="perm-available-h" data-list="available">
          <h3 class="m-0 text-sm font-semibold" id="perm-available-h">{ps("lists.available")}</h3>
          <p class="m-0 text-xs text-muted">{ps("lists.availableLede")}</p>
          <ul class={PL_LIST} aria-labelledby="perm-available-h">
            <For each={props.view.available}>
              {(row) => (
                <li class={PL_ROW} data-available={row.item}>
                  <span class={PL_MAIN}>
                    <ItemHead row={row} title={titleOf(row.item)} />
                    <Says key="lists.availableSays" row={row} title={titleOf(row.item)} />
                  </span>
                  <span class={PL_BUTTONS}>
                    <Button
                      size="small"
                      disabled={props.busy}
                      data-action="grant-again"
                      aria-label={ps("lists.grantAgainLabel", { item: named(row) })}
                      onPress={() => { props.onChange({ grant: [row.item] }); }}
                    >
                      {ps("lists.grantAgain")}
                    </Button>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </section>
      </Show>
      <section class="flex flex-col gap-1" aria-labelledby="perm-blocked-h" data-list="blocked">
        <h3 class="m-0 text-sm font-semibold" id="perm-blocked-h">{ps("lists.blocked")}</h3>
        <Show
          when={props.view.blocked.length > 0}
          fallback={<p class="m-0 text-xs text-muted" data-empty="blocked">Nothing is blocked: what is not granted asks, or is refused, by the approval level.</p>}
        >
          <ul class={PL_LIST} aria-labelledby="perm-blocked-h">
            <For each={props.view.blocked}>
              {(row) => (
                <li class={PL_ROW} data-blocked={row.item}>
                  <span class={PL_MAIN}>
                    <ItemHead row={row} title={titleOf(row.item)} />
                    <Says key="lists.blockedSays" row={row} title={titleOf(row.item)} />
                  </span>
                  <span class={PL_BUTTONS}>
                    <Button
                      size="small"
                      disabled={props.busy}
                      data-action="unblock"
                      aria-label={ps("lists.unblockLabel", { item: named(row) })}
                      onPress={() => { props.onChange({ unblock: [row.item] }); }}
                    >
                      {ps("lists.unblock")}
                    </Button>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </section>
    </div>
  );
}

function GrantedRow(props: { row: PermissionRow; title: string | null; busy: boolean; onChange: (change: ItemsChange) => void }) {
  const program = () => (props.row.item.startsWith("program:") ? props.row.item.slice("program:".length) : null);
  const named = () => props.title ?? props.row.item;
  return (
    <li class={PL_ROW} data-granted={props.row.item} data-anchor={program() === null ? undefined : grantProgramAnchor(program() ?? "")}>
      <span class={PL_MAIN}>
        <ItemHead row={props.row} title={props.title} />
        <Says key="lists.grantedSays" row={props.row} title={props.title} values={{ origin: originWords(props.row.origin, levelName) }} />
        <Show when={program() !== null}>
          <span class={PL_META} data-part="program-path">
            {props.row.path === undefined ? ps("lists.notOnPath") : ps("lists.runsFrom", { path: props.row.path })}
          </span>
        </Show>
      </span>
      <span class={PL_BUTTONS}>
        <Button
          size="small"
          disabled={props.busy}
          data-action="block"
          aria-label={ps("lists.blockLabel", { item: named() })}
          onPress={() => { props.onChange({ block: [props.row.item] }); }}
        >
          {ps("lists.block")}
        </Button>
        <Button
          size="small"
          disabled={props.busy}
          data-action="remove"
          aria-label={ps("lists.removeLabel", { item: named() })}
          onPress={() => { props.onChange({ remove: [props.row.item] }); }}
        >
          {ps("lists.remove")}
        </Button>
      </span>
    </li>
  );
}
