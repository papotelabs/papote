// What a plugin requests, as the add card lists it (wiki: Permissions and approval levels › 3,
// Adding and updating): each requested item in words with its size, a checkbox, ticked but for the
// `optional` ones, and why the plugin asks, as its manifest says it (shown as plain text, never as
// instructions). An unticked item is not granted: it stays not listed, so a tool call that needs it
// is judged by the agent's approval level. Under them, each tool with the size its manifest declares
// (a plugin can understate it: the Risk sizes table overrides it). Without `onToggle` the list is
// read only (an update's, a store page's); `disabled` greys the boxes while their answer is sent.

import type { RequestView } from "@bindings/RequestView";
import type { ToolView } from "@bindings/ToolView";
import { For, Show, createUniqueId } from "solid-js";
import { secretTitleOf } from "../../state/pluginPage";
import { InlineMarkdown } from "../settings/InlineMarkdown";
import { ps } from "../settings/permissionStrings";
import { SizeChip } from "../settings/SizeChip";
import { Checkbox } from "../lib";
import { PCHIP } from "./grantLook";

export function RequestList(props: {
  plugin: string;
  requests: readonly RequestView[];
  tools?: readonly ToolView[];
  /** The items left unticked. */
  declined?: readonly string[];
  onToggle?: (item: string, ticked: boolean) => void;
  /** The boxes shown but not pressable, while what they decide is being sent; false if left out. */
  disabled?: boolean;
  /** Each secret's label, by id (`permissions.secrets`): a secret is named by it rather than by its id. */
  secretTitles?: Readonly<Record<string, string>>;
}) {
  const ticked = (item: string) => !(props.declined ?? []).includes(item);
  /** What the item lets happen: a secret by its title, anything else as the core words it. */
  const words = (r: RequestView) => {
    const title = secretTitleOf(r.item, props.plugin, props.secretTitles ?? {});
    return title === null ? r.words : ps("lists.secretSays", { title });
  };
  // The checkbox's name is the words it shows (WCAG 2.5.3, label in name); the item as written describes it.
  const base = createUniqueId();
  const itemId = (index: number) => `req-${base}-${index}`;
  return (
    <div class="flex flex-col gap-2" data-requests={props.plugin}>
      <ul class="m-0 flex list-none flex-col gap-[0.35rem] p-0" aria-label={`What ${props.plugin} asks for`}>
        <For each={props.requests}>
          {(r, i) => (
            <li class="flex flex-col gap-[0.1rem] text-sm" data-request={r.item} data-ticked={ticked(r.item) ? "true" : "false"}>
              <span class="flex flex-wrap items-center gap-2">
                <Show when={props.onToggle} fallback={<span><InlineMarkdown text={words(r)} /></span>}>
                  {(toggle) => (
                    <Checkbox
                      label={words(r)}
                      labelView={<InlineMarkdown text={words(r)} />}
                      checked={ticked(r.item)}
                      disabled={props.disabled === true}
                      aria-describedby={itemId(i())}
                      onChange={(on) => { if (props.disabled !== true) toggle()(r.item, on); }}
                    />
                  )}
                </Show>
                <SizeChip size={r.size} />
                <Show when={r.optional === true}><span class="text-xs text-muted">optional</span></Show>
                <Show when={r.glob}><span class="text-xs text-pending-text" data-part="glob">covers more than one thing</span></Show>
              </span>
              <span class="flex flex-wrap items-baseline gap-x-2 ps-[1.45rem] text-xs text-muted">
                <span class={PCHIP} id={itemId(i())}>{r.item}</span>
                <Show when={r.version}>{(v) => <span>version {v()}</span>}</Show>
                <Show when={r.why}>{(w) => <span class="italic" data-part="why">“{w()}”</span>}</Show>
              </span>
            </li>
          )}
        </For>
      </ul>
      <Show when={(props.tools?.length ?? 0) > 0}>
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs" data-part="tools" aria-label={`Tools of ${props.plugin}`}>
          <span class="text-muted">Its tools:</span>
          <For each={props.tools}>
            {(t) => (
              <span class="inline-flex items-center gap-1" data-tool={t.name}>
                <span class={PCHIP}>{t.name}</span>
                <SizeChip size={t.size} />
              </span>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
