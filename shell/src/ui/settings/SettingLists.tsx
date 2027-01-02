// The list editors of a plugin's settings page (wiki: Plugin manifest, "The form"): a list of text
// (a glob list when its format is `glob`: one removable entry each, an add field, Browse… and a
// note on globs) and a list of paths (one PathField per entry). Each change of the list is saved at
// once: an entry added (Enter, Add, a pick, or text left in the add field when the focus leaves the
// list), removed, or a path committed; a change refused is not drawn (the list shows what is saved),
// and an entry refused goes back to the add field. Escape in the add field empties it. Browse… lists the
// plugin's own granted folders only, and adds the pick relative to the workspace folder (wiki: File
// selector, "The first plugin use: plugin settings"). The path fields save as they commit
// (PathField's `saveAtOnce`), Escape putting the path in use back.

import { For, Show, createEffect, createSignal, on } from "solid-js";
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
  /** The entries the core refused, for the add field one after the other: the list shows only what is saved. */
  returned?: readonly string[];
  glob: boolean;
  disabled: boolean;
  browse?: ListBrowse;
  onChange: (items: string[]) => void;
}) {
  const [adding, setAdding] = createSignal("");
  const [flash, setFlash] = createSignal<number | null>(null);
  const [note, setNote] = createSignal<string | null>(null);
  const [open, setOpen] = createSignal(false);
  // Each refusal (a save clears the last one as it starts) puts its entry back, unless something else was typed since.
  // Several refused at once come back one after the other: the next takes the field once the last was added.
  const [waiting, setWaiting] = createSignal<readonly string[]>([]);
  createEffect(on(() => props.returned, (texts) => {
    const fresh = (texts ?? []).filter((text) => text !== adding() && !waiting().includes(text));
    if (fresh.length === 0) return;
    if (adding().trim() !== "") {
      // Something is in the field: the refused entries wait behind it.
      setWaiting([...waiting(), ...fresh]);
      return;
    }
    setFlash(null);
    setAdding(fresh[0] ?? "");
    setWaiting([...waiting(), ...fresh.slice(1)]);
  }));
  /** The add field once its text was taken: the next refused entry, else empty. */
  const emptied = () => {
    const [next, ...rest] = waiting();
    setWaiting(rest);
    setAdding(next ?? "");
  };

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

  /** Text left in the add field when the focus leaves it for outside the list is added, as Enter would. */
  const left = (e: FocusEvent & { currentTarget: HTMLDivElement }) => {
    const next = e.relatedTarget;
    if (!(e.target instanceof HTMLInputElement) || (next instanceof Node && e.currentTarget.contains(next))) return;
    if (adding().trim() === "" || props.disabled) return;
    add(adding());
    emptied();
  };

  return (
    <div class="flex flex-col gap-2" data-list={props.setting} onFocusOut={left}>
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
            if (e.isComposing) return;
            if (e.key === "Escape" && adding() !== "") {
              // Empties the field only: a panel or dialog around keeps Escape for the next press.
              e.preventDefault();
              e.stopPropagation();
              emptied();
              setNote(null);
              return;
            }
            if (e.key !== "Enter") return;
            // Enter adds the entry, saved at once; it does not submit the form.
            e.preventDefault();
            add(adding());
            emptied();
          }}
        />
        <IconButton icon="plus" label={st("list.add")} disabled={props.disabled || adding().trim() === ""} data-action="add-entry" onPress={() => { add(adding()); emptied(); }} />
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

/** What a path field of a setting tells besides its committed path: typing, and Escape. */
interface PathTyping {
  /** Typed, not yet committed (the field checks it first). */
  onType?: (text: string) => void;
  /** Escape: the path in use is shown again; true when another text was shown. */
  onRevert?: () => boolean;
}

/** One path setting's field, its value relative to the workspace folder (wiki: File selector). */
export function SettingPath(props: PathTyping & {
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
      saveAtOnce
      resolve={(text) => { const f = folder(); return f === null ? text : resolveIn(f, text); }}
      accept={(path) => { const f = folder(); return f === null || relativeTo(f, path) === null ? OUTSIDE_WORKSPACE : null; }}
      onInput={(text) => { props.onType?.(text); }}
      onRevert={() => props.onRevert?.() === true}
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
export function SettingFolder(props: PathTyping & {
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
      saveAtOnce
      onInput={(text) => { props.onType?.(text); }}
      onRevert={() => props.onRevert?.() === true}
      onChange={(pick) => { props.onChange(pick.path); }}
    />
  );
}

/**
 * A list of paths, one field each. Add opens an empty field of its own, outside the list until a
 * path is committed in it: an empty entry is no change, so nothing is saved for it.
 */
export function PathList(props: {
  setting: string;
  title: string;
  items: readonly string[];
  mode: PickMode;
  extensions: readonly string[];
  disabled: boolean;
  browse: ListBrowse;
  onChange: (items: string[]) => void;
  /** An entry typed in, not yet committed: the list as it would be. */
  onType?: (items: string[]) => void;
}) {
  const [adding, setAdding] = createSignal(false);
  const set = (index: number, value: string) => { props.onChange(props.items.map((v, i) => (i === index ? value : v))); };
  const typed = (index: number, text: string) => { props.onType?.(props.items.map((v, i) => (i === index ? text : v))); };
  const entry = (label: string, value: string, onChange: (v: string) => void, onType: (t: string) => void) => (
    <SettingPath
      label={label}
      value={value}
      mode={props.mode}
      extensions={props.extensions}
      disabled={props.disabled}
      browse={props.browse}
      onChange={onChange}
      onType={onType}
    />
  );
  return (
    <div class="flex flex-col gap-2" data-list={props.setting}>
      <For each={props.items}>
        {(path, i) => (
          <div class={PATH_ROW} data-entry={path}>
            {entry(st("path.label", { title: props.title, n: i() + 1 }), path, (v) => { set(i(), v); }, (t) => { typed(i(), t); })}
            <IconButton icon="x" label={st("list.remove", { entry: path })} disabled={props.disabled} data-action="remove-entry" onPress={() => { props.onChange(props.items.filter((_, k) => k !== i())); }} />
          </div>
        )}
      </For>
      <Show when={adding()}>
        <div class={PATH_ROW} data-entry="">
          {entry(
            st("path.label", { title: props.title, n: props.items.length + 1 }),
            "",
            (v) => { if (v !== "") { setAdding(false); props.onChange([...props.items, v]); } },
            (t) => { props.onType?.([...props.items, t]); },
          )}
          <IconButton icon="x" label={st("list.removeNew")} disabled={props.disabled} data-action="remove-entry" onPress={() => { setAdding(false); }} />
        </div>
      </Show>
      <div>
        <IconButton icon="plus" label={st("list.addLabel", { title: props.title })} disabled={props.disabled || adding()} data-action="add-entry" onPress={() => { setAdding(true); }} />
      </div>
    </div>
  );
}
