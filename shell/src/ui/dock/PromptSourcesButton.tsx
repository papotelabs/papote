// A reply's instructions (state/promptSources.ts): on a reply whose model call recorded them, a
// quiet "Instructions" button beside the turn's name line, "Instructions changed" when that call
// was given other instructions than the call before. Pressing it opens a popover listing each file
// (what part it is, its path, where it comes from, its short fingerprint, the whole one in its
// tooltip and copied by its button) and, on a change, which files differ, or that only the parts
// Papote writes did. Escape, a press outside or the button again closes it.

import type { PromptSource } from "@bindings/PromptSource";
import { For, Show, createSignal } from "solid-js";
import { shortFingerprint, type PromptView, type SourceDiff } from "../../state/promptSources";
import { kindText, originText, pst } from "../../state/promptStrings";
import { Button, Code, CopyButton, Popover } from "../lib";
import { copyShownCode } from "../lib/MarkdownTree";
import * as L from "./look";

/** `message`: the reply's id, for the popover's id. */
export function PromptSourcesButton(props: { message: string; view: PromptView }) {
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  const changed = () => props.view.changes !== null;
  const panelId = () => `instructions-${props.message}`;
  return (
    <span class={L.PROMPT_PLACE}>
      <Button
        ref={setAnchor}
        emphasis="low"
        tone={changed() ? "primary" : "neutral"}
        icon="file-text"
        title={pst(changed() ? "button.changedTitle" : "button.title")}
        aria-haspopup="dialog"
        aria-controls={panelId()}
        data-action="prompt-sources"
        data-changed={changed() ? "" : undefined}
        onPress={() => setOpen(!open())}
      >
        {pst(changed() ? "button.changed" : "button")}
      </Button>
      <Popover open={open()} anchor={anchor()} placement="bottom-start" label={pst("popover")} id={panelId()} width={26} onClose={() => setOpen(false)}>
        <div class={L.PROMPT_POP} data-prompt-sources="">
          <Show when={props.view.changes}>
            {(changes) => (
              <section data-prompt-changes="">
                <h3 class={L.POP_LABEL}>{pst("changes")}</h3>
                <Show when={changes().length > 0} fallback={<p class={L.PROMPT_NOTE} data-prompt-generated="">{pst("changes.generated")}</p>}>
                  <ul class={L.PROMPT_LIST}>
                    <For each={changes()}>{(d) => <SourceRow source={d.source} diff={d} />}</For>
                  </ul>
                </Show>
              </section>
            )}
          </Show>
          <section>
            <h3 class={L.POP_LABEL}>{pst("files")}</h3>
            <Show when={props.view.sources.sources.length > 0} fallback={<p class={L.PROMPT_NOTE}>{pst("files.none")}</p>}>
              <ul class={L.PROMPT_LIST}>
                <For each={props.view.sources.sources}>{(s) => <SourceRow source={s} />}</For>
              </ul>
            </Show>
          </section>
          <p class={L.PROMPT_NOTE}>
            {pst("whole")} <Fingerprint value={props.view.sources.fingerprint} />
          </p>
        </div>
      </Popover>
    </span>
  );
}

/** One file: what part it is and its path, then where it comes from and its fingerprint; `diff`: how it changed. */
function SourceRow(props: { source: PromptSource; diff?: SourceDiff }) {
  return (
    <li class={L.PROMPT_ROW} data-prompt-source={props.source.path} data-change={props.diff?.change}>
      {/* The spaces between the parts: the flex line drops them, a screen reader reads them. */}
      <span class={L.PROMPT_ROW_TOP}>
        <Show when={props.diff}>{(d) => <><span class={L.PROMPT_CHANGE[d().change]}>{pst(`change.${d().change}`)}</span>{" "}</>}</Show>
        <span class={L.PROMPT_KIND}>{kindText(props.source.kind)}</span>{" "}
        <span class={L.PROMPT_PATH}><Code>{props.source.path}</Code></span>
      </span>{" "}
      <span class={L.PROMPT_META}>
        <span>{originText(props.source.origin)}</span>{" "}
        <Fingerprint value={props.source.fingerprint} />
        <Show when={props.diff?.change === "changed" && props.diff}>
          {(d) => <>{" "}<span data-prompt-was="">{pst("change.was", { fingerprint: shortFingerprint(d().before) })}</span></>}
        </Show>
      </span>
    </li>
  );
}

/** The first 12 hex digits, the whole id in the tooltip and on the clipboard. */
function Fingerprint(props: { value: string }) {
  return (
    <span class="inline-flex items-center gap-1">
      <span title={pst("fingerprint.title", { fingerprint: props.value })} data-fingerprint={props.value}><Code>{shortFingerprint(props.value)}</Code></span>
      <CopyButton size="small" text={props.value} copy={copyShownCode} copyLabel={pst("copy")} />
    </span>
  );
}
