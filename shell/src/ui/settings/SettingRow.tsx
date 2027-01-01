// One setting of a plugin's settings page, drawn from its schema (wiki: Plugin manifest, "The
// form"): its title and description (its inline Markdown drawn), the control its type and format
// call for, what the file holds that does not apply (and Approve or Discard for a `sensitive`
// value, the control locked meanwhile: the core saves nothing over it), the
// core's refusal of the last save (a list then shows what is saved, its refused entry back in the
// add field), and Reset to default when the file overrides it, whose tooltip
// says the default. The row carries `data-setting="<key>"`, so a link can point at it. A switch, a
// choice, a list's change or a pick is saved at once (`onSet`); typed text when the field is left
// or on Enter (`onEdit`, then `onCommit`), Escape putting the value in use back (`onRevert`).

import type { SettingIssue } from "@bindings/SettingIssue";
import type { SettingSchema } from "@bindings/SettingSchema";
import { Match, Show, Switch, createSignal } from "solid-js";
import { escapeHidden } from "../../state/escapeHidden";
import { isMachineFolder } from "../../state/folderSetting";
import { fieldKindOf, optionsOf, type Draft } from "../../state/pluginSettings";
import { settingAnchor } from "../../state/settingsAnchor";
import { Button, Select, SwitchControl, TextField, Tooltip } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { settingEntries } from "./settingsMenus";
import { NMAIN, NMETA } from "../look";
import { commitKeys } from "./commitKeys";
import { PS_BLOCK, PS_CONTROL, PS_ISSUE, SETROW_STACK, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { st } from "./pluginSettingsStrings";
import { PathList, SettingFolder, SettingPath, StringList, type ListBrowse } from "./SettingLists";
import { InlineMarkdown } from "./InlineMarkdown";
import { SettingChoices } from "./SettingChoices";
import { defaultWords } from "./settingDefault";
import type { SaveStatus } from "../../state/fieldSaves";
import { sst } from "./saveStatusStrings";

export interface SettingRowProps {
  setting: string;
  schema: SettingSchema;
  /** What the form shows: the draft, else the value in use. */
  draft: Draft;
  /** The value in use (what a save under way sends laid over): what a list shows once its change was refused. Absent: the draft. */
  inUse?: Draft;
  overridden: boolean;
  issue: SettingIssue | undefined;
  /** The core's refusal of the last save, or the form's own check. */
  error: string | undefined;
  /** Saving is not possible now (no folder, a folder gone). */
  disabled: boolean;
  file: string;
  browse: ListBrowse;
  /** Typed text changed: kept until committed. */
  onEdit: (draft: Draft) => void;
  /** The typed field was left, or Enter pressed. */
  onCommit: () => void;
  /** Escape: the value in use shown again; false when it was already. */
  onRevert: () => boolean;
  /** A switch, a choice, a list or a pick changed: saved at once. */
  onSet: (draft: Draft) => void;
  /** A path field, which keeps its text until it is checked, was typed in: what to save should the page move on first. */
  onType: (draft: Draft) => void;
  onReset: () => void;
  onApprove: (value: unknown) => void;
  /** "Saving…" or "Saved." while the last save was this field's: drawn by its Reset to default (read out by the form's own status). */
  saved?: SaveStatus;
}

/**
 * A value as a line of text: a string as it is, anything else as JSON; controls and bidi or
 * zero-width characters written as `\u{XXXX}`, so a value shown for Approve reads as the bytes
 * approved (one holding U+202E would otherwise show reversed).
 */
function shown(value: unknown): string {
  if (Array.isArray(value)) return value.map(shown).join(", ");
  if (value === undefined) return "";
  return escapeHidden(typeof value === "string" ? value : JSON.stringify(value));
}

const asText = (d: Draft) => (typeof d === "string" ? d : "");
const asList = (d: Draft) => (Array.isArray(d) ? d : []);

/**
 * A list's entries as drawn: what is saved once its change was refused (`error`), never the
 * refused entry; and the text of each refused entry for the add field.
 */
function listOf(draft: Draft, inUse: Draft | undefined, error: string | undefined): { items: string[]; returned: string[] } {
  if (error === undefined || inUse === undefined) return { items: asList(draft), returned: [] };
  const saved = asList(inUse);
  const added = asList(draft).filter((entry) => !saved.includes(entry));
  return { items: saved, returned: added };
}

export function SettingRow(props: SettingRowProps) {
  const kind = () => fieldKindOf(props.schema);
  /** A folder of this computer, kept in Papote (state/folderSetting.ts). */
  const machine = () => isMachineFolder(props.schema);
  const id = () => `ps-${props.setting}`;
  /** The file holds a value of this setting waiting for approval: the core saves nothing over it, so the control waits for Approve or Discard. */
  const locked = () => props.disabled || props.issue?.kind === "needsApproval";
  const title = () => props.schema.title ?? props.setting;
  /** Reset to default's tooltip: the default in words, none when it has none. */
  const resetTip = () => { const words = defaultWords(props.schema); return words === null ? null : st("field.default", { value: words }); };
  const [resetButton, setResetButton] = createSignal<HTMLButtonElement>();
  // A control too wide to stand beside the words takes a line of its own, as does the note of a kind not drawn yet.
  const wide = () => ["glob-list", "path-list", "text-list", "choice-list", "path", "unsupported"].includes(kind());
  const describedBy = () => [`${id()}-hint`, props.error ? `${id()}-error` : undefined].filter(Boolean).join(" ");
  const invalid = () => (props.error ? "true" : undefined);
  // eslint-disable-next-line solid/reactivity -- read in the field's blur and key handlers
  const typed = commitKeys(() => { props.onCommit(); }, () => props.onRevert());
  /** Reset to default when overridden | Copy key; a field inside keeps its edit menu. */
  const menu = (el: HTMLElement) => {
    // eslint-disable-next-line solid/reactivity -- read when the menu opens, as an onClick is
    contextMenu(el, () => settingEntries({ key: props.setting, overridden: props.overridden, disabled: props.disabled }, props.onReset));
  };

  const words = () => (
    <div class={NMAIN}>
      <b id={`${id()}-label`}>{title()}</b>
      <span class={NMETA} id={`${id()}-hint`}>
        <Show when={props.schema.description}>{(d) => <InlineMarkdown text={d()} />}</Show>
        <Show when={machine()}> {st("field.machine", { file: props.file })}</Show>
      </span>
      <Show when={props.issue}>
        {(issue) => (
          <p class={PS_ISSUE} data-issue={issue().kind}>
            <Switch fallback={st("field.issue", { value: shown(issue().value), reason: issue().reason })}>
              <Match when={issue().kind === "needsApproval"}>
                {st("field.needsApproval", { value: shown(issue().value) })}
                <Button tone="primary" disabled={props.disabled} data-action="approve-setting" onPress={() => { props.onApprove(issue().value); }}>
                  {st("field.approve")}
                </Button>
                <Button emphasis="low" disabled={props.disabled} data-action="discard-setting" onPress={() => { props.onReset(); }}>
                  {st("field.discard")}
                </Button>
              </Match>
            </Switch>
          </p>
        )}
      </Show>
      <Show when={props.overridden || props.saved}>
        <span class="flex flex-wrap items-center gap-2">
          <Show when={props.overridden}>
            <Button
              ref={setResetButton}
              emphasis="low"
              disabled={props.disabled}
              aria-label={st("field.resetLabel", { title: title() })}
              data-action="reset-setting"
              onPress={() => { props.onReset(); }}
            >
              {st("field.reset")}
            </Button>
            <Show when={resetTip()}>{(tip) => <Tooltip target={resetButton()} text={tip()} />}</Show>
          </Show>
          <Show when={props.saved}>{(s) => <span class="text-xs text-muted" aria-hidden="true" data-row-save={s()}>{sst(s())}</span>}</Show>
        </span>
      </Show>
    </div>
  );

  const error = () => (
    <Show when={props.error}>{(m) => <p class={WS_FIELD_ERROR} id={`${id()}-error`} role="alert">{m()}</p>}</Show>
  );

  const control = () => (
    <Switch>
      <Match when={kind() === "switch"}>
        <SwitchControl label={title()} labelHidden checked={props.draft === true} disabled={locked()} aria-describedby={describedBy()} onChange={(on) => { props.onSet(on); }} />
      </Match>
      <Match when={kind() === "number"}>
        <label class={WS_UNIT}>
          <TextField
            class="font-mono"
            type="number"
            inputmode={props.schema.type === "integer" ? "numeric" : "decimal"}
            min={props.schema.minimum}
            max={props.schema.maximum}
            aria-labelledby={`${id()}-label`}
            aria-describedby={describedBy()}
            aria-invalid={invalid()}
            value={asText(props.draft)}
            disabled={locked()}
            onInput={(v) => { props.onEdit(v); }}
            onBlur={typed.onBlur}
            onKeyDown={typed.onKeyDown}
          />
          <Show when={props.schema.unit}>{(u) => <span>{u()}</span>}</Show>
        </label>
      </Match>
      <Match when={kind() === "select"}>
        <Select
          aria-labelledby={`${id()}-label`}
          aria-describedby={describedBy()}
          aria-invalid={invalid()}
          value={asText(props.draft)}
          options={optionsOf(props.schema)}
          disabled={locked()}
          onChange={(v) => { props.onSet(v); }}
        />
      </Match>
      <Match when={kind() === "text"}>
        <TextField
          aria-labelledby={`${id()}-label`}
          aria-describedby={describedBy()}
          aria-invalid={invalid()}
          spellcheck={false}
          value={asText(props.draft)}
          disabled={locked()}
          onInput={(v) => { props.onEdit(v); }}
          onBlur={typed.onBlur}
          onKeyDown={typed.onKeyDown}
        />
      </Match>
      <Match when={kind() === "path" && machine()}>
        <SettingFolder
          setting={props.setting}
          label={title()}
          value={asText(props.draft)}
          writable={props.schema.pathAccess === "write"}
          disabled={locked()}
          error={props.error}
          onChange={(v) => { props.onSet(v); }}
          onType={(v) => { props.onType(v); }}
          onRevert={() => props.onRevert()}
        />
      </Match>
      <Match when={kind() === "path"}>
        <SettingPath
          setting={props.setting}
          label={title()}
          labelHidden
          value={asText(props.draft)}
          mode={props.schema.pathMode ?? "any"}
          extensions={props.schema.pathExtensions ?? []}
          disabled={locked()}
          error={props.error}
          browse={props.browse}
          onChange={(v) => { props.onSet(v); }}
          onType={(v) => { props.onType(v); }}
          onRevert={() => props.onRevert()}
        />
      </Match>
      <Match when={kind() === "glob-list" || kind() === "text-list"}>
        <StringList
          setting={props.setting}
          title={title()}
          items={listOf(props.draft, props.inUse, props.error).items}
          returned={listOf(props.draft, props.inUse, props.error).returned}
          glob={kind() === "glob-list"}
          disabled={locked()}
          browse={kind() === "glob-list" ? props.browse : undefined}
          onChange={(items) => { props.onSet(items); }}
        />
      </Match>
      <Match when={kind() === "choice-list"}>
        <SettingChoices
          setting={props.setting}
          schema={props.schema}
          items={asList(props.draft)}
          disabled={locked()}
          labelledBy={`${id()}-label`}
          describedBy={describedBy()}
          onChange={(items) => { props.onSet(items); }}
        />
      </Match>
      <Match when={kind() === "path-list"}>
        <PathList
          setting={props.setting}
          title={title()}
          items={asList(props.draft)}
          mode={props.schema.pathMode ?? "any"}
          extensions={props.schema.pathExtensions ?? []}
          disabled={locked()}
          browse={props.browse}
          onChange={(items) => { props.onSet(items); }}
          onType={(items) => { props.onType(items); }}
        />
      </Match>
      <Match when={kind() === "secret"}>
        <p class="m-0 text-xs text-muted">{st("field.secret")}</p>
      </Match>
      <Match when={kind() === "unsupported"}>
        <p class="m-0 text-xs text-muted">{st("field.unsupported", { file: props.file })}</p>
      </Match>
    </Switch>
  );

  return (
    <Show
      when={wide()}
      fallback={
        <div class={SETROW_STACK} data-setting={props.setting} data-anchor={settingAnchor(props.setting)} ref={menu}>
          {words()}
          <div class={PS_CONTROL}>
            {control()}
            {error()}
          </div>
        </div>
      }
    >
      <div class={PS_BLOCK} data-setting={props.setting} data-anchor={settingAnchor(props.setting)} ref={menu}>
        {words()}
        {control()}
        {/* A path field shows its own error under it. */}
        <Show when={kind() !== "path"}>{error()}</Show>
      </div>
    </Show>
  );
}
