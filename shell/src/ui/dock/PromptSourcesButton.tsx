// A reply's instructions (state/promptSources.ts): on a reply whose model call recorded them, a
// quiet "Instructions" button beside the turn's name line, "Instructions changed" when that call
// was given other instructions than the call before. Pressing it opens a popover listing each file
// (what part it is, its path, where it comes from, its short fingerprint, the whole one in its
// tooltip and copied by its button) and, on a change, which files differ, or that only the parts
// Papote writes did. Escape, a press outside or the button again closes it.
// Beside each fingerprint, when the Files plugin is added to the conversation's workspace, a
// button opens the exact text sent (that file as it was read, or the whole instruction set) in
// the Files tab, read-only (state/promptText.ts); without Files there is no such button. Where it
// is drawn says which workspace, conversation and plugins: the scope its links resolve in.

import type { PromptSource } from "@bindings/PromptSource";
import { For, Show, createMemo, createSignal } from "solid-js";
import { shortFingerprint, type PromptView, type SourceDiff } from "../../state/promptSources";
import { kindText, originText, pst } from "../../state/promptStrings";
import { openSentText, sentTab } from "../../state/promptText";
import { Button, Code, CopyButton, IconButton, Popover } from "../lib";
import { copyShownCode } from "../lib/MarkdownTree";
import { useLinkScope } from "../links/linkContext";
import * as L from "./look";

/** Opens the text of `fingerprint` as sent at `at` (ms); `name`: the file's path, null for the whole instruction set. */
type See = (fingerprint: string, name: string | null, at: number) => void;

/** `message`: the reply's id, for the popover's id. */
export function PromptSourcesButton(props: { message: string; view: PromptView }) {
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  const changed = () => props.view.changes !== null;
  const panelId = () => `instructions-${props.message}`;
  const scope = useLinkScope();
  /** Where a text sent opens: the conversation's workspace and its Files tab; null without them (no button). */
  const place = createMemo(() => {
    const [workspace, conversation, segment] = [scope.workspace(), scope.conversation(), sentTab(scope.plugins())];
    return workspace === null || conversation === null || segment === null ? null : { workspace, conversation, segment };
  });
  /** What a press does: the popover closes, the text opens in the Files tab. */
  const seeText: See = (fingerprint, name, at) => {
    const p = place();
    if (p === null) return;
    setOpen(false);
    void openSentText({ workspace: p.workspace, conversation: p.conversation, fingerprint, name, at }, p.segment);
  };
  /** Absent: no button. */
  const see = (): See | undefined => (place() === null ? undefined : seeText);
  /** A removed file was last sent with the call before; the others with this one. */
  const sentAt = (d?: SourceDiff) => (d?.change === "removed" ? props.view.beforeAt ?? props.view.at : props.view.at);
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
                    <For each={changes()}>{(d) => <SourceRow source={d.source} diff={d} at={sentAt(d)} see={see()} />}</For>
                  </ul>
                </Show>
              </section>
            )}
          </Show>
          <section>
            <h3 class={L.POP_LABEL}>{pst("files")}</h3>
            <Show when={props.view.sources.sources.length > 0} fallback={<p class={L.PROMPT_NOTE}>{pst("files.none")}</p>}>
              <ul class={L.PROMPT_LIST}>
                <For each={props.view.sources.sources}>{(s) => <SourceRow source={s} at={sentAt()} see={see()} />}</For>
              </ul>
            </Show>
          </section>
          <p class={L.PROMPT_NOTE}>
            {pst("whole")} <Fingerprint value={props.view.sources.fingerprint} name={null} at={props.view.at} see={see()} />
          </p>
        </div>
      </Popover>
    </span>
  );
}

/** One file: what part it is and its path, then where it comes from and its fingerprint; `diff`: how it changed. `see`: opens its text as sent at `at`. */
function SourceRow(props: { source: PromptSource; diff?: SourceDiff; at: number; see: See | undefined }) {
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
        <Fingerprint value={props.source.fingerprint} name={props.source.path} at={props.at} see={props.see} />
        <Show when={props.diff?.change === "changed" && props.diff}>
          {(d) => <>{" "}<span data-prompt-was="">{pst("change.was", { fingerprint: shortFingerprint(d().before) })}</span></>}
        </Show>
      </span>
    </li>
  );
}

/**
 * The first 12 hex digits, the whole id in the tooltip and on the clipboard; with `see`, a button
 * that opens the text it names as sent at `at`: the file `name`, or the whole instruction set (null).
 */
function Fingerprint(props: { value: string; name: string | null; at: number; see: See | undefined }) {
  return (
    <span class="inline-flex items-center gap-1">
      <span title={pst("fingerprint.title", { fingerprint: props.value })} data-fingerprint={props.value}><Code>{shortFingerprint(props.value)}</Code></span>
      <CopyButton size="small" text={props.value} copy={copyShownCode} copyLabel={pst("copy")} />
      <Show when={props.see}>
        {(see) => (
          <IconButton
            size="small"
            icon="eye"
            label={pst(props.name === null ? "see.whole" : "see")}
            data-action={props.name === null ? "see-sent-whole" : "see-sent"}
            onPress={() => { see()(props.value, props.name, props.at); }}
          />
        )}
      </Show>
    </span>
  );
}
