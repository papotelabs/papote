// The editor's prompt (wiki: Prepared conversations › Screens › 3 and 3b): the Jinja template's
// text area, its label saying what the current form does with it (sent when Start is pressed, or
// opened unsent in the composer), the Insert bar, the core's live check (a template error with its
// line, Go to line and the closing tag when that is the real fix; a check that could not run, with
// a retry), and the warning listing the env variables the template reads.

import { Show } from "solid-js";
import { listText } from "../../state/catalog";
import type { CheckState } from "../../state/preparedCheck";
import type { SharedFacts } from "../../state/preparedForm";
import { lineRange } from "../../state/preparedInsert";
import type { InputForm } from "../../state/preparedInputs";
import { pst, pstCount } from "../../state/preparedSettingsStrings";
import { Button, TextArea } from "../lib";
import { NOTICE, NOTICE_BAD } from "../look";
import { PreparedInsert } from "./PreparedInsert";
import { PC_CHECK, PC_CHECK_ACTS, PC_ERR, PC_NOTE, PC_PROMPT_LBL, PC_TPL_AREA, PC_TPL_BOX } from "./preparedLook";

/** What a start does with the current form: the dialog sends, the composer does not; unknown until checked. */
export type PromptMode = "dialog" | "composer" | "unknown";

export function PreparedPrompt(props: {
  id: string;
  value: string;
  mode: PromptMode;
  /** The shell's own fault (empty, too long), under the field. */
  error: string | undefined;
  check: CheckState;
  shared: SharedFacts;
  inputs: readonly InputForm[];
  envAllowed: boolean;
  /** The env names the last valid check found. */
  env: readonly string[];
  disabled: boolean;
  onInput: (value: string) => void;
  onRetry: () => void;
}) {
  let area: HTMLTextAreaElement | undefined;
  const errorId = () => `${props.id}-error`;
  const checkId = () => `${props.id}-check`;
  const failed = () => (props.check.status === "failed" ? props.check : null);
  const unreachable = () => (props.check.status === "unreachable" ? props.check : null);
  const described = () => [props.error !== undefined ? errorId() : null, failed() !== null ? checkId() : null].filter((x) => x !== null).join(" ") || undefined;
  const hint = () => pst(props.mode === "dialog" ? "edit.prompt.dialog" : props.mode === "composer" ? "edit.prompt.composer" : "edit.prompt.syntax");

  /** Selects line `line` of the template, scrolled to, with the focus in it. */
  const goTo = (line: number) => {
    const el = area;
    if (!el) return;
    const range = lineRange(props.value, line);
    el.focus();
    el.setSelectionRange(range.start, range.end);
    // The line's place in the box, by its share of the lines: the area has no API for a line's offset.
    const lines = props.value.split("\n").length;
    el.scrollTop = Math.max(0, ((line - 1) / Math.max(1, lines)) * el.scrollHeight - el.clientHeight / 2);
  };
  const fixAtEnd = (tag: string) => {
    const text = props.value + tag;
    props.onInput(text);
    area?.focus();
    area?.setSelectionRange(text.length, text.length);
  };

  return (
    <>
      <label class={PC_PROMPT_LBL} for={props.id} data-part="prompt-label">
        {pst("edit.prompt")}<small>({hint()})</small>
      </label>
      <div class={PC_TPL_BOX}>
        <TextArea
          ref={(el: HTMLTextAreaElement) => { area = el; }}
          id={props.id}
          class={PC_TPL_AREA}
          rows={10}
          spellcheck={false}
          aria-invalid={props.error !== undefined || failed() !== null}
          aria-describedby={described()}
          value={props.value}
          disabled={props.disabled}
          data-field="prompt"
          onInput={(v) => { props.onInput(v); }}
        />
        <PreparedInsert
          area={() => area}
          value={props.value}
          shared={props.shared}
          inputs={props.inputs}
          envAllowed={props.envAllowed}
          envUsed={props.env}
          disabled={props.disabled}
          onInput={props.onInput}
        />
      </div>
      <Show when={props.error}>{(e) => <p class={PC_ERR} id={errorId()} data-field-error="prompt">{e()}</p>}</Show>
      {/* One live region holds every check result, the error's heading and message included, so a
          screen reader announces "Template error, line N" as it announces "Template valid". */}
      <div role="status" data-part="check" data-check={props.check.status}>
        <Show when={props.check.status === "checking"}><p class={PC_NOTE}>{pst("check.checking")}</p></Show>
        <Show when={props.check.status === "valid"}><p class={PC_NOTE}>{pst("check.valid")}</p></Show>
        <Show when={failed()}>
          {(f) => (
            <div class={`${NOTICE_BAD} ${PC_CHECK}`} id={checkId()} data-part="template-error">
              <b>{f().line === undefined ? pst("check.error") : pst("check.error.line", { line: f().line ?? 0 })}</b>
              <span class="text-xs">{f().message}</span>
              <div class={PC_CHECK_ACTS}>
                <Show when={f().line}>{(line) => <Button size="small" data-action="check-goto" onPress={() => { goTo(line()); }}>{pst("check.goto", { line: line() })}</Button>}</Show>
                <Show when={f().fix}>
                  {(tag) => <Button size="small" emphasis="low" data-action="check-fix" onPress={() => { fixAtEnd(tag()); }}>{pst("check.fix", { tag: tag() })}</Button>}
                </Show>
              </div>
            </div>
          )}
        </Show>
        <Show when={unreachable()}>
          {(u) => (
            <div class={`${NOTICE} ${PC_CHECK}`} data-part="check-unreachable">
              <span>{pst("check.unreachable", { message: u().message })}</span>
              <div class={PC_CHECK_ACTS}><Button size="small" data-action="check-retry" onPress={props.onRetry}>{pst("check.retry")}</Button></div>
            </div>
          )}
        </Show>
      </div>
      <Show when={props.check.status !== "valid"}><p class={PC_NOTE}>{pst("check.note")}</p></Show>
      <Show when={props.env.length > 0}>
        <div class={`${NOTICE} ${PC_CHECK}`} data-part="env-warning">
          <b>{pstCount("env.title", props.env.length, { names: listText(props.env) })}</b>
          <span class="text-xs">{pstCount("env.text", props.env.length)}</span>
        </div>
      </Show>
    </>
  );
}
