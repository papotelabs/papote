// One setting of a plugin's settings page, drawn from its schema (wiki: Plugin manifest, "The
// form"): its title, description and default, the control its type and format call for, what the
// file holds that does not apply (and Approve for a `sensitive` value), the core's refusal of the
// last save, and Reset to default when the file overrides it. The row carries
// `data-setting="<key>"`, so a link can point at it.

import type { SettingIssue } from "@bindings/SettingIssue";
import type { SettingSchema } from "@bindings/SettingSchema";
import { Match, Show, Switch } from "solid-js";
import { escapeHidden } from "../../state/escapeHidden";
import { isMachineFolder } from "../../state/folderSetting";
import { fieldKindOf, optionsOf, type Draft } from "../../state/pluginSettings";
import { settingAnchor } from "../../state/settingsAnchor";
import { Button, Select, SwitchControl, TextField } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { settingEntries } from "./settingsMenus";
import { NMAIN, NMETA } from "../look";
import { PS_BLOCK, PS_CONTROL, PS_ISSUE, SETROW_STACK, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { st } from "./pluginSettingsStrings";
import { PathList, SettingFolder, SettingPath, StringList, type ListBrowse } from "./SettingLists";

export interface SettingRowProps {
  setting: string;
  schema: SettingSchema;
  /** What the form shows: the draft, else the value in use. */
  draft: Draft;
  overridden: boolean;
  issue: SettingIssue | undefined;
  /** The core's refusal of the last save, or the form's own check. */
  error: string | undefined;
  /** Saving is not possible now (no folder, a folder gone), or a save runs. */
  disabled: boolean;
  file: string;
  browse: ListBrowse;
  onDraft: (draft: Draft) => void;
  onReset: () => void;
  onApprove: (value: unknown) => void;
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

export function SettingRow(props: SettingRowProps) {
  const kind = () => fieldKindOf(props.schema);
  /** A folder of this computer, kept in Papote (state/folderSetting.ts). */
  const machine = () => isMachineFolder(props.schema);
  const id = () => `ps-${props.setting}`;
  const title = () => props.schema.title ?? props.setting;
  /** The default as the hint words it: a select's option title, anything else the value as text. */
  const defaultText = () => {
    const value = props.schema.default;
    if (kind() === "select") {
      const option = optionsOf(props.schema).find((o) => o.value === JSON.stringify(value));
      if (option) return option.label;
    }
    return shown(value);
  };
  const wide = () => ["glob-list", "path-list", "text-list", "path"].includes(kind());
  const describedBy = () => [`${id()}-hint`, props.error ? `${id()}-error` : undefined].filter(Boolean).join(" ");
  const invalid = () => (props.error ? "true" : undefined);
  /** Reset to default when overridden | Copy key; a field inside keeps its edit menu. */
  const menu = (el: HTMLElement) => {
    // eslint-disable-next-line solid/reactivity -- read when the menu opens, as an onClick is
    contextMenu(el, () => settingEntries({ key: props.setting, overridden: props.overridden, disabled: props.disabled }, props.onReset));
  };

  const words = () => (
    <div class={NMAIN}>
      <b id={`${id()}-label`}>{title()}</b>
      <span class={NMETA} id={`${id()}-hint`}>
        <Show when={props.schema.description}>{(d) => <>{d()} </>}</Show>
        {props.schema.default === undefined ? st("field.noDefault") : st("field.default", { value: defaultText() })}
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
              </Match>
            </Switch>
          </p>
        )}
      </Show>
      <Show when={props.overridden}>
        <span>
          <Button emphasis="low" disabled={props.disabled} data-action="reset-setting" onPress={() => { props.onReset(); }}>
            {st("field.reset")}
          </Button>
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
        <SwitchControl label={title()} labelHidden checked={props.draft === true} disabled={props.disabled} aria-describedby={describedBy()} onChange={(on) => { props.onDraft(on); }} />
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
            disabled={props.disabled}
            onInput={(v) => { props.onDraft(v); }}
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
          disabled={props.disabled}
          onChange={(v) => { props.onDraft(v); }}
        />
      </Match>
      <Match when={kind() === "text"}>
        <TextField
          aria-labelledby={`${id()}-label`}
          aria-describedby={describedBy()}
          aria-invalid={invalid()}
          spellcheck={false}
          value={asText(props.draft)}
          disabled={props.disabled}
          onInput={(v) => { props.onDraft(v); }}
        />
      </Match>
      <Match when={kind() === "path" && machine()}>
        <SettingFolder
          setting={props.setting}
          label={title()}
          value={asText(props.draft)}
          writable={props.schema.pathAccess === "write"}
          disabled={props.disabled}
          error={props.error}
          onChange={(v) => { props.onDraft(v); }}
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
          disabled={props.disabled}
          error={props.error}
          browse={props.browse}
          onChange={(v) => { props.onDraft(v); }}
        />
      </Match>
      <Match when={kind() === "glob-list" || kind() === "text-list"}>
        <StringList
          setting={props.setting}
          title={title()}
          items={asList(props.draft)}
          glob={kind() === "glob-list"}
          disabled={props.disabled}
          browse={kind() === "glob-list" ? props.browse : undefined}
          onChange={(items) => { props.onDraft(items); }}
        />
      </Match>
      <Match when={kind() === "path-list"}>
        <PathList
          setting={props.setting}
          title={title()}
          items={asList(props.draft)}
          mode={props.schema.pathMode ?? "any"}
          extensions={props.schema.pathExtensions ?? []}
          disabled={props.disabled}
          browse={props.browse}
          onChange={(items) => { props.onDraft(items); }}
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
