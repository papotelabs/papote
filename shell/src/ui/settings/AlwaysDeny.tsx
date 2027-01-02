// The Always deny section of Settings › Agents & models › Approval levels (wiki: Permissions and approval
// levels › 4), anchored `#always-deny`: the items of one scope (a workspace's, or the template's)
// refused at once, with no card, after the locked rows and before any level's rule. Read with
// `settings.alwaysDeny`; **Add** and **Remove** save the whole list with `settings.saveAlwaysDeny`,
// which answers it as kept. The typed item stays until the save succeeds (ItemRowForm.tsx). The
// row **Try it** answered with, when it is one of them, is marked.

import type { LevelScope, Matched } from "../../api/levelWire";
import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { connection, messageOf } from "../../state/client";
import { RULE_KINDS, itemWords, kindWords } from "../../state/levelRules";
import { Button, IconButton, type Choice } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { ItemRowForm } from "./ItemRowForm";
import { levelForm } from "./levelKept";
import { lv } from "./levelStrings";
import { LV_BUTTONS, LV_DENY_ROW, LV_HIT, LV_ITEM, LV_ITEM_CODE, LV_ITEM_NAME, LV_RULES } from "./levelsLook";
import { CARD } from "./look";

const KIND_CHOICES: Choice[] = RULE_KINDS.map((k) => ({ value: k.kind, label: kindWords(k.kind) }));

/** The list's state: read, failed to read, or not yet answered. */
type Load = { status: "loading" } | { status: "error"; message: string } | { status: "ready"; items: string[] };

export function AlwaysDeny(props: {
  scope: LevelScope;
  /** The template's list: its intro says only workspaces created later start with it. */
  template: boolean;
  hit: Matched | null;
  /** The list as read or kept, for the levels below (Try it's words, "Never used"). */
  onItems: (items: readonly string[]) => void;
}) {
  const [load, setLoad] = createSignal<Load>({ status: "loading" });
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** The last read or save asked: an older answer is dropped, as is any once the section is gone. */
  let ticket = 0;
  onCleanup(() => { ticket += 1; });

  const kept = (items: string[]) => {
    setLoad({ status: "ready", items });
    props.onItems(items);
  };
  const read = () => {
    const mine = ++ticket;
    setLoad({ status: "loading" });
    connection.request("settings.alwaysDeny", { scope: props.scope }).then(
      ({ items }) => { if (mine === ticket) kept(items); },
      (err: unknown) => { if (mine === ticket) setLoad({ status: "error", message: messageOf(err) }); },
    );
  };
  onMount(read);

  const items = (): string[] => {
    const l = load();
    return l.status === "ready" ? l.items : [];
  };
  /** Saves `next` whole; true once kept. */
  const save = async (next: string[]): Promise<boolean> => {
    if (busy()) return false;
    setBusy(true);
    setError(null);
    const mine = ++ticket;
    try {
      const answer = await connection.request("settings.saveAlwaysDeny", { scope: props.scope, items: next });
      if (mine === ticket) kept(answer.items);
      return true;
    } catch (err) {
      if (mine === ticket) setError(messageOf(err));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const isHit = (i: number) => {
    const h = props.hit;
    return h !== null && h.row === "always-deny" && h.index === i;
  };

  return (
    <section class={CARD} aria-labelledby="always-deny-h" aria-busy={load().status === "loading" || busy()} id="always-deny" data-part="always-deny">
      <div>
        <h2 id="always-deny-h">{lv("deny.title")}</h2>
        <p class="text-xs text-muted">{lv(props.template ? "deny.introTemplate" : "deny.intro")}</p>
      </div>
      <Show when={error()}>{(m) => <div class={NOTICE_BAD} role="alert" data-view-error="always-deny">{m()}</div>}</Show>
      <Show when={load().status !== "loading"} fallback={<output class={LOADING_LINE}>{lv("deny.loading")}</output>}>
        <Show
          when={load().status === "ready"}
          fallback={
            <div class={NOTICE_BAD} role="alert" data-view-error="always-deny-read">
              {(() => { const l = load(); return l.status === "error" ? l.message : ""; })()}{" "}
              <Button size="small" data-action="always-deny-retry" onPress={read}>{lv("deny.retry")}</Button>
            </div>
          }
        >
          <Show when={items().length > 0} fallback={<p class="m-0 text-sm text-muted" data-part="always-deny-empty">{lv("deny.empty")}</p>}>
            <ul class={LV_RULES} aria-label={lv("deny.label")}>
              <For each={items()}>
                {(item, i) => (
                  <li class={isHit(i()) ? `${LV_DENY_ROW} ${LV_HIT}` : LV_DENY_ROW} data-row="always-deny" data-index={i()} data-deny-item={item}>
                    <span class={LV_ITEM}>
                      <span class={LV_ITEM_NAME}>{itemWords(item)}</span>
                      <span class={LV_ITEM_CODE}>{item}</span>
                    </span>
                    <span class="text-sm font-semibold">{lv("deny.state")}</span>
                    <span class={LV_BUTTONS}>
                      <IconButton
                        icon="trash-2"
                        size="small"
                        label={lv("deny.remove", { item })}
                        disabled={busy()}
                        data-action="remove-always-deny"
                        onPress={() => { void save(items().filter((_, j) => j !== i())); }}
                      />
                    </span>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <ItemRowForm
            label={lv("deny.add")}
            kinds={KIND_CHOICES}
            busy={busy()}
            taken={(item) => (items().includes(item) ? lv("deny.taken", { item }) : null)}
            onAdd={(item) => save([...items(), item])}
            place={levelForm(props.scope === "template" ? null : props.scope.workspace, "deny/add")}
            data-part="add-always-deny"
            data-action="add-always-deny"
          />
        </Show>
      </Show>
    </section>
  );
}
