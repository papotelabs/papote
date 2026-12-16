// The locked rows of Settings › Agents & models › Approval levels (wiki: Permissions and approval levels
// › 4): they answer before Always deny and every level, always Ask, and are not stored, so they are
// shown read only. The server sends them with each level (`LevelEntry.locked`); the page passes
// the shown level's. The row **Try it** answered with, when it is one of them, is marked.

import type { LevelRule, Matched } from "../../api/levelWire";
import { For, Show } from "solid-js";
import { itemWords } from "../../state/levelRules";
import { lv } from "./levelStrings";
import { LV_HIT, LV_ITEM, LV_ITEM_CODE, LV_RULE_FIXED, LV_RULES, LV_WORDS, TAG_QUIET } from "./levelsLook";
import { CARD } from "./look";

export function LockedRows(props: { rows: readonly LevelRule[] | null; hit: Matched | null }) {
  const isHit = (i: number) => {
    const h = props.hit;
    return h !== null && h.row === "locked" && h.index === i;
  };
  return (
    <section class={CARD} aria-labelledby="locked-rows-h" id="locked-rows" data-part="locked-rows">
      <div>
        <h2 id="locked-rows-h">{lv("lockedRows.title")}</h2>
        <p class="text-xs text-muted">{lv("lockedRows.intro")}</p>
      </div>
      <Show when={props.rows} fallback={<p class="m-0 text-xs text-muted">{lv("lockedRows.none")}</p>}>
        {(rows) => (
          <ul class={LV_RULES} aria-label={lv("lockedRows.title")}>
            <For each={rows()}>
              {(row, i) => (
                <li class={isHit(i()) ? `${LV_RULE_FIXED} ${LV_HIT}` : LV_RULE_FIXED} data-row="locked" data-index={i()}>
                  <span class={LV_ITEM}>
                    <span class={LV_ITEM_CODE}>{row.item}</span>
                    <span class={LV_WORDS}>
                      {lv(row.size === "large" ? "locked.wordsLarge" : "locked.words", { words: itemWords(row.item) })}
                    </span>
                  </span>
                  <span class={TAG_QUIET}>{lv("locked.tag")}</span>
                  <span class="text-sm font-semibold">{lv("locked.state")}</span>
                </li>
              )}
            </For>
          </ul>
        )}
      </Show>
    </section>
  );
}
