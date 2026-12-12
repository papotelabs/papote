// The list editors of a plugin's settings page (wiki: Plugin manifest, "The form"): a list of text
// (a glob list when its format is `glob`: one removable entry each, an add field, Browse… and a
// note on globs) and a list of paths (one PathField per entry). Each edits the page's draft; Save
// writes it. Browse… lists the plugin's own granted folders only, and adds the pick relative to
// the workspace folder (wiki: File selector, "The first plugin use: plugin settings").

import { For, Show, createSignal } from "solid-js";
import { shellBrowser } from "../../state/fs";
import { OUTSIDE_WORKSPACE, globEntryOf, pathValueOf, withEntry } from "../../state/pluginSettings";
import { Button, FileDialog, IconButton, PathField, TextField, type FileBrowser, type PickMode } from "../lib";
import { relativeTo, resolveIn } from "../lib/fileBrowse";
import { cx } from "../lib/native";
import { st } from "./pluginSettingsStrings";
import { GRANT_ADD } from "./look";

const LIST = "m-0 flex list-none flex-wrap gap-2 p-0";
const ENTRY = cx(
  "inline-flex items-center gap-1 rounded-pill border border-border bg-surface-2 ps-[0.6rem] pe-[0.15rem] font-mono text-xs",
  "data-flash:border-accent data-flash:bg-accent-soft data-flash:text-accent-text",
);
const PATH_ROW = "flex items-end gap-2 [&>.ui-path-field]:flex-1";

/** Where Browse… may look and what it adds against: the plugin's browser and the workspace folder. */
export interface ListBrowse {
  browser: FileBrowser;
  /** The workspace folder; null when it has none (Browse… is off and says why). */
  folder: string | null;
}

/** A pick outside the workspace folder cannot be written relatively: Choose is off there. */
function insideOnly(folder: string) {
  return (path: string) => (pathValueOf(folder, path) === null ? OUTSIDE_WORKSPACE : null);
}

export function StringList(props: {
  setting: string;
  title: string;
  items: readonly string[];
  glob: boolean;
  disabled: boolean;
  browse?: ListBrowse;
  onChange: (items: string[]) => void;
}) {
  const [adding, setAdding] = createSignal("");
  const [flash, setFlash] = createSignal<number | null>(null);
  const [note, setNote] = createSignal<string | null>(null);
  const [open, setOpen] = createSignal(false);

  /** Adds `entry`, or marks the row that already holds it. */
  const add = (entry: string) => {
    const text = entry.trim();
    if (text === "") return;
    const next = withEntry(props.items, text);
    setFlash(next.at);
    setNote(next.added ? null : st("list.already", { entry: text }));
    if (next.added) props.onChange(next.list);
  };
  /** Browse… with a folder to add against; null when it is off. */
  const browsing = () => { const b = props.browse; return b && b.folder !== null ? { browser: b.browser, folder: b.folder } : null; };
  const remove = (index: number) => {
    setFlash(null);
    setNote(null);
    props.onChange(props.items.filter((_, i) => i !== index));
  };

  return (
    <div class="flex flex-col gap-2" data-list={props.setting}>
      <Show when={props.items.length > 0} fallback={<p class="m-0 text-xs text-muted">{st("list.empty")}</p>}>
        <ul class={LIST}>
          <For each={props.items}>
            {(entry, i) => (
              <li class={ENTRY} data-entry={entry} data-flash={flash() === i() ? "" : undefined}>
                <span class="[overflow-wrap:anywhere]">{entry}</span>
                <IconButton icon="x" size="small" label={st("list.remove", { entry })} disabled={props.disabled} data-action="remove-entry" onPress={() => { remove(i()); }} />
              </li>
            )}
          </For>
        </ul>
      </Show>
      <div class={GRANT_ADD}>
        <TextField
          class="font-mono"
          aria-label={st("list.addLabel", { title: props.title })}
          spellcheck={false}
          autocomplete="off"
          value={adding()}
          disabled={props.disabled}
          data-part="add-entry"
          onInput={(v) => { setAdding(v); setNote(null); }}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.isComposing) return;
            // Enter adds the entry; it does not save the form.
            e.preventDefault();
            add(adding());
            setAdding("");
          }}
        />
        <IconButton icon="plus" label={st("list.add")} disabled={props.disabled || adding().trim() === ""} data-action="add-entry" onPress={() => { add(adding()); setAdding(""); }} />
        <Show when={props.browse}>
          {(b) => (
            <Button
              size="large"
              aria-haspopup="dialog"
              aria-label={st("list.browseLabel", { title: props.title })}
              title={b().folder === null ? st("list.noFolder") : undefined}
              disabled={props.disabled || b().folder === null}
              data-action="browse"
              onPress={() => { setOpen(true); }}
            >
              {st("list.browse")}
            </Button>
          )}
        </Show>
      </div>
      <Show when={note()}>{(m) => <output class="block m-0 text-xs text-muted">{m()}</output>}</Show>
      <Show when={props.glob}><p class="m-0 text-xs text-muted">{st("list.glob")}</p></Show>
      <Show when={browsing()}>
        {(b) => (
          <FileDialog
            open={open()}
            title={st("list.dialog", { title: props.title })}
            confirm={st("list.dialogConfirm")}
            mode="any"
            browser={b().browser}
            start={b().folder}
            accept={insideOnly(b().folder)}
            onChoose={(path, kind) => {
              setOpen(false);
              const entry = props.glob ? globEntryOf(b().folder, path, kind) : pathValueOf(b().folder, path);
              if (entry !== null) add(entry);
            }}
            onClose={() => { setOpen(false); }}
          />
        )}
      </Show>
    </div>
  );
}

/** One path setting's field, its value relative to the workspace folder (wiki: File selector). */
export function SettingPath(props: {
  setting?: string;
  label: string;
  labelHidden?: boolean;
  value: string;
  mode: PickMode;
  extensions: readonly string[];
  disabled: boolean;
  error?: string | null;
  browse: ListBrowse;
  onChange: (value: string) => void;
}) {
  const folder = () => props.browse.folder;
  return (
    <PathField
      label={props.label}
      labelHidden={props.labelHidden}
      mode={props.mode}
      browser={props.browse.browser}
      value={props.value}
      extensions={props.extensions}
      disabled={props.disabled || folder() === null}
      error={props.error}
      data-setting-field={props.setting}
      start={folder() ?? undefined}
      resolve={(text) => { const f = folder(); return f === null ? text : resolveIn(f, text); }}
      accept={(path) => { const f = folder(); return f === null || relativeTo(f, path) === null ? OUTSIDE_WORKSPACE : null; }}
      onChange={(pick) => {
        const f = folder();
        if (pick.path === "" || f === null) {
          props.onChange(pick.path);
          return;
        }
        const rel = pathValueOf(f, pick.path);
        if (rel !== null) props.onChange(rel);
      }}
    />
  );
}

/**
 * A folder of this computer (`pathScope: "absolute"`): typed or picked anywhere on the machine, kept
 * as its absolute path, checked to exist (and to be writable when the setting needs `files.write`).
 */
export function SettingFolder(props: {
  setting: string;
  label: string;
  value: string;
  writable: boolean;
  disabled: boolean;
  error?: string | null;
  onChange: (value: string) => void;
}) {
  const browser = shellBrowser();
  return (
    <PathField
      label={props.label}
      labelHidden
      mode="folder"
      browser={browser}
      value={props.value}
      writable={props.writable}
      disabled={props.disabled}
      error={props.error}
      data-setting-field={props.setting}
      data-scope="absolute"
      start={props.value === "" ? undefined : props.value}
      onChange={(pick) => { props.onChange(pick.path); }}
    />
  );
}

export function PathList(props: {
  setting: string;
  title: string;
  items: readonly string[];
  mode: PickMode;
  extensions: readonly string[];
  disabled: boolean;
  browse: ListBrowse;
  onChange: (items: string[]) => void;
}) {
  const set = (index: number, value: string) => { props.onChange(props.items.map((v, i) => (i === index ? value : v))); };
  return (
    <div class="flex flex-col gap-2" data-list={props.setting}>
      <For each={props.items}>
        {(entry, i) => (
          <div class={PATH_ROW} data-entry={entry}>
            <SettingPath
              label={st("path.label", { title: props.title, n: i() + 1 })}
              value={entry}
              mode={props.mode}
              extensions={props.extensions}
              disabled={props.disabled}
              browse={props.browse}
              onChange={(v) => { set(i(), v); }}
            />
            <IconButton icon="x" label={st("list.remove", { entry })} disabled={props.disabled} data-action="remove-entry" onPress={() => { props.onChange(props.items.filter((_, k) => k !== i())); }} />
          </div>
        )}
      </For>
      <div>
        <IconButton icon="plus" label={st("list.addLabel", { title: props.title })} disabled={props.disabled} data-action="add-entry" onPress={() => { props.onChange([...props.items, ""]); }} />
      </div>
    </div>
  );
}
