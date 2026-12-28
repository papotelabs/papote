// `ui-file-dialog`: Papote's own file and folder picker (wiki: File selector, "The dialog"), a
// modal over the library's Dialog. One folder at a time, listed through the `browser` it is given
// (the whole machine for the shell, a plugin's granted folders for a plugin): a path field, Up,
// breadcrumbs, the entries in a virtual list (folders first, in the locale's order), a hidden
// files check box, and Cancel / Choose. The caller owns `open`; Choose calls `onChoose`, the caller
// closes it. A folder that cannot be read shows why in the list's place, and the path field, the
// breadcrumbs and Up still work. No key pressed inside reaches what is under the dialog.
// Right-click menus (fileDialogMenu.ts): an entry's or a crumb's Open, the path field's Go to this
// path, then Copy path and Show hidden files; the list draws its rows' menu itself (VirtualList).

import type { FsEntry } from "@bindings/FsEntry";
import type { FsKind } from "@bindings/FsKind";
import type { FsListResult } from "@bindings/FsListResult";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup } from "solid-js";
import { Button, IconButton } from "./Button";
import { SEPARATOR, contextMenu, type MenuEntry } from "./contextMenu";
import { fileDialogEntries, type FileMenuFacts } from "./fileDialogMenu";
import { Menu } from "./Menu";
import { MenuEntries } from "./MenuEntries";
import { mt } from "./menuStrings";
import { fieldMenu } from "./textMenu";
import { Dialog } from "./Dialog";
import { Checkbox, TextField } from "./fields";
import { Glyph } from "./Icon";
import { Spinner } from "./layout";
import { VirtualList, type RowInfo } from "./VirtualList";
import {
  baseName,
  choosable,
  collapseCrumbs,
  crumbsOf,
  dirName,
  enterable,
  formatDate,
  formatSize,
  joinPath,
  nameCompare,
  pickOf,
  sortEntries,
  type FileBrowser,
  type PickMode,
  type Top,
} from "./fileBrowse";
import { browseErrorOf, countsText, entryIcon, folderMessage, startsOf, titleKey, whyText } from "./fileDialogWords";
import { fcount, ft } from "./fileStrings";
import { cx } from "./native";
import { InvestigateError } from "../InvestigateButton";

const BODY = "ui-file-dialog flex flex-col gap-3";
const PATH_ROW = "flex items-center gap-2 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:font-mono [&_.ui-text-field[aria-invalid=true]]:border-bad-text";
const CRUMBS = "m-0 flex list-none flex-wrap items-center gap-[2px] p-0 text-xs [&_.ui-button]:max-inline-[14rem] [&_.ui-button]:truncate";
const CRUMB_SEP = "text-muted rtl:-scale-x-100";
/**
 * The list's place: one height whatever the folder, so the dialog does not jump. In a short window
 * it is the window less what the dialog draws around it (about 25rem), so Cancel and Choose stay in view.
 */
const PLACE = "flex flex-col block-[min(24rem,100dvh_-_25rem)] min-block-[9rem] min-inline-0 rounded-sm border border-border bg-surface [--list-min:4.5rem]";
const PLACE_NOTE = "m-auto flex items-center gap-2 p-4 text-center text-sm text-muted";
const PLACE_ERROR = "m-auto max-inline-[28rem] p-4 text-center text-sm text-bad-text";
const ROW_META = "text-xs text-muted tabular-nums";
/** One line: the hidden entries' check box, what the folder holds (or why Choose is off), then the buttons. */
const FOOT = "flex flex-wrap items-center gap-x-4 gap-y-2";
const HIDDEN = "flex-none text-muted";
const STATUS = "m-0 min-inline-[6rem] flex-1 text-xs text-muted";
const ACTIONS = "ms-auto flex gap-2";

/** Show hidden files: remembered for the session, for every picker. */
const [showHidden, setShowHidden] = createSignal(false);

type Listing =
  | { status: "loading"; path: string }
  | { status: "ready"; result: FsListResult }
  | { status: "error"; path: string; message: string };

export interface FileDialogProps {
  open: boolean;
  /** Shown as it is; by `mode` when absent ("Choose a folder"). */
  title?: string;
  mode: PickMode;
  browser: FileBrowser;
  /** `file` mode: the extensions that may be chosen, lowercase without the dot; others are dimmed. */
  extensions?: readonly string[];
  /** The pick must be in a place with write access. */
  writable?: boolean;
  /** The choice it opens on: that folder, or a file's folder with the file highlighted. */
  value?: string;
  /** The folder it opens at when `value` is empty or cannot be listed (several: the first that lists); the top when none can. */
  start?: string | readonly string[];
  /** The choosing button's label; Choose when absent. */
  confirm?: string;
  /** The caller's own rule for a pick: a reason Choose is off, or null to allow it. */
  accept?: ((path: string, kind: FsKind) => string | null);
  /** What a path that does not exist is told with; the library's own words when absent. */
  notFound?: string;
  onChoose: (path: string, kind: FsKind) => void;
  onClose: (reason: "escape" | "outside" | "button") => void;
  id?: string;
  "data-node"?: string;
}

export function FileDialog(props: FileDialogProps) {
  const domId = `ui-file-dialog-${createUniqueId()}`;
  const compare = nameCompare();
  const [listing, setListing] = createSignal<Listing>({ status: "loading", path: "" });
  const [top, setTop] = createSignal<Top>({ kind: "machine" });
  const [fieldText, setFieldText] = createSignal("");
  const [fieldError, setFieldError] = createSignal<string | null>(null);
  const [highlight, setHighlight] = createSignal<string | null>(null);
  const [focusKey, setFocusKey] = createSignal<string | undefined>(undefined);
  let list: HTMLDivElement | undefined;
  let field: HTMLInputElement | undefined;
  let upButton: HTMLButtonElement | undefined;
  let ticket = 0;
  /** The folder listed next takes the keyboard: the dialog's first, and one opened from the list, Up or a crumb. */
  let focusOnReady = false;
  onCleanup(() => { ticket += 1; });

  const result = () => { const l = listing(); return l.status === "ready" ? l.result : null; };
  const extensions = () => props.extensions ?? [];
  const entries = createMemo(() => sortEntries(result()?.entries ?? [], compare));
  const indexes = createMemo(() => entries().map((_, i) => i));
  const highlighted = createMemo(() => entries().find((e) => e.name === highlight()) ?? null);
  const atMachineTop = () => !props.browser.scoped && result()?.path === "";

  const show = (r: FsListResult, select: string | null) => {
    setListing({ status: "ready", result: r });
    setFieldText(r.path);
    setFieldError(null);
    setHighlight(select);
    setFocusKey(select ?? undefined);
    settleFocus();
  };

  /**
   * Once a folder is listed, or cannot be: the keyboard goes to its list (to Up when it draws none)
   * if that was asked, or if nothing holds it (the list it was in is gone). A field or the switch keeps it.
   */
  const settleFocus = () => {
    const at = document.activeElement;
    if (!focusOnReady && at !== null && at !== document.body) return;
    focusOnReady = false;
    queueMicrotask(() => { (list?.isConnected === true ? list : upButton)?.focus(); });
  };

  /** Lists `path`. From the path field a failure is said under it and the list stays. `focus`: its list takes the keyboard. */
  const go = async (path: string, opts: { fromField?: boolean; select?: string | null; focus?: boolean } = {}) => {
    ticket += 1;
    const mine = ticket;
    focusOnReady = opts.focus ?? (focusOnReady && !opts.fromField);
    if (!opts.fromField) setListing({ status: "loading", path });
    try {
      const r = await props.browser.list(path, { hidden: showHidden() });
      if (mine === ticket) show(r, opts.select ?? null);
    } catch (e) {
      if (mine !== ticket) return;
      const error = browseErrorOf(e);
      const dir = error.reason === "not-a-folder" ? dirName(path) : null;
      // A file typed or given: its folder, the file highlighted.
      if (dir !== null && opts.select === undefined) {
        void go(dir, { ...opts, select: baseName(path) });
        return;
      }
      const message = error.reason === "not-found" && props.notFound !== undefined ? props.notFound : folderMessage(error);
      if (opts.fromField) setFieldError(message);
      else {
        setListing({ status: "error", path, message });
        setFieldText(path);
        settleFocus();
      }
    }
  };

  /** Opens at the first of `value`, `start` that lists, else at the top. */
  const openAt = async (candidates: readonly string[]) => {
    ticket += 1;
    const mine = ticket;
    setListing({ status: "loading", path: candidates[0] ?? "" });
    for (const c of candidates) {
      try {
        const r = await props.browser.list(c, { hidden: showHidden() });
        if (mine === ticket) show(r, null);
        return;
      } catch (e) {
        if (mine !== ticket) return;
        const dir = browseErrorOf(e).reason === "not-a-folder" ? dirName(c) : null;
        if (dir !== null) {
          void go(dir, { select: baseName(c) });
          return;
        }
      }
    }
    void go("");
  };

  /** What a plugin's top holds, for the breadcrumbs: one granted folder, or several. */
  const learnTop = async () => {
    if (!props.browser.scoped) {
      setTop({ kind: "machine" });
      return;
    }
    try {
      const r = await props.browser.list("", { hidden: false });
      setTop({ kind: "roots", roots: r.path === "" ? r.entries.map((e) => e.name) : [r.path] });
    } catch {
      setTop({ kind: "roots", roots: [] });
    }
  };

  createEffect(on(() => props.open, (open) => {
    if (!open) {
      ticket += 1;
      return;
    }
    focusOnReady = true;
    setFieldError(null);
    void learnTop();
    void openAt(startsOf([props.value ?? "", ...startsOf(props.start)]));
  }));

  // The hidden files switch lists the folder again, keeping the highlight.
  createEffect(on(showHidden, () => {
    const r = result();
    if (props.open && r) void go(r.path, { select: highlight() });
  }, { defer: true }));

  const upTarget = (): string | null => {
    const l = listing();
    if (l.status === "ready") return l.result.parent;
    if (l.status === "error") return l.path === "" ? null : (dirName(l.path) ?? "");
    return null;
  };
  const up = () => {
    const to = upTarget();
    if (to === null) return;
    const from = result()?.path ?? null;
    void go(to, { select: from === null || from === "" ? null : baseName(from), focus: true });
  };

  const pick = createMemo(() => {
    const r = result();
    if (!r) return { ok: false as const, why: "none" as const };
    return pickOf(
      { folder: r.path, access: r.access, highlighted: highlighted() },
      { mode: props.mode, extensions: extensions(), writable: props.writable ?? false, accept: props.accept },
    );
  });
  const choose = () => {
    const p = pick();
    if (p.ok) props.onChoose(p.path, p.kind);
  };

  const readOnlyHere = () => (props.writable ?? false) && result()?.access === "read";
  const rowOf = (e: FsEntry): RowInfo => {
    const can = choosable(e, props.mode, extensions());
    const blocked = !can && !enterable(e);
    return {
      key: e.name,
      label: e.name,
      depth: 0,
      expanded: null,
      dim: blocked || (props.mode === "folder" && e.kind !== "folder"),
      disabled: blocked || readOnlyHere() || (props.mode === "folder" && e.kind !== "folder"),
      icon: atMachineTop() ? "hard-drive" : entryIcon(e),
    };
  };

  const activate = (index: number) => {
    const e = entries()[index];
    const r = result();
    if (!e || !r) return;
    if (enterable(e)) {
      void go(joinPath(r.path, e.name), { focus: true });
      return;
    }
    if (props.mode !== "folder" && choosable(e, props.mode, extensions())) {
      setHighlight(e.name);
      choose();
    }
  };

  const crumbs = createMemo(() => {
    const l = listing();
    const path = l.status === "ready" ? l.result.path : l.path;
    return collapseCrumbs(crumbsOf(path, top(), { computer: ft("dialog.computer"), granted: ft("dialog.granted") }));
  });

  const status = () => {
    // Why Choose is off, unless it only waits for a highlight: then the counts.
    const p = pick();
    const why = p.ok || p.why === "need-file" || p.why === "need-entry" ? null : whyText(p.why);
    if (why !== null) return why;
    const r = result();
    return r ? countsText(r.path, entries(), props.mode) : "";
  };

  /** The menu of an entry or of the list's empty space, which the list leaves to the dialog. */
  const [rowMenu, setRowMenu] = createSignal<{ entries: MenuEntry[]; at: { x: number; y: number }; near: HTMLElement | undefined } | null>(null);
  const [rowMenuOpen, setRowMenuOpen] = createSignal(false);
  const menuOf = (f: Omit<FileMenuFacts, "hidden">, open: () => void, go: () => void = () => undefined) =>
    fileDialogEntries({ ...f, hidden: showHidden() }, { open, go, setHidden: setShowHidden });
  /** What the folder listed copies, off any entry. */
  const here = () => result()?.path ?? "";
  const entryMenu = (index: number | null): MenuEntry[] => {
    const e = index === null ? undefined : entries()[index];
    if (!e) return menuOf({ open: null, typed: null, path: here() }, () => undefined);
    const opens = enterable(e) || (props.mode !== "folder" && choosable(e, props.mode, extensions()));
    // eslint-disable-next-line solid/reactivity -- run when the item is picked, as an onClick is
    return menuOf({ open: { disabled: !opens }, typed: null, path: joinPath(here(), e.name) }, () => { activate(index ?? -1); });
  };

  const title = () => props.title ?? ft(titleKey(props.mode));

  const onKeys = (e: KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      field?.focus();
      field?.select();
    }
    // Escape is the dialog's own (its cancel); nothing else leaves it.
    if (e.key !== "Escape") e.stopPropagation();
  };

  return (
    <Dialog open={props.open} title={title()} size="wide" onClose={(reason) => { props.onClose(reason); }} id={props.id} data-node={props["data-node"]}>
      <div class={BODY} onKeyDown={onKeys} ref={(el) => { contextMenu(el, () => menuOf({ open: null, typed: null, path: here() }, () => undefined)); }}>
        <div class={PATH_ROW}>
          <IconButton ref={(el: HTMLButtonElement) => { upButton = el; }} icon="arrow-up" label={ft("dialog.up")} disabled={upTarget() === null} data-action="file-dialog-up" onPress={up} />
          <TextField
            ref={(el) => {
              field = el;
              // Its edit menu, then Go to this path (as Enter does).
              contextMenu(el, () => [
                ...fieldMenu(el),
                SEPARATOR,
                ...menuOf({ open: null, typed: fieldText(), path: "" }, () => undefined, () => { void go(fieldText().trim(), { fromField: true }); }),
              ]);
            }}
            aria-label={ft("dialog.path")}
            placeholder={ft("dialog.pathHint")}
            spellcheck={false}
            autocomplete="off"
            value={fieldText()}
            aria-invalid={fieldError() ? "true" : undefined}
            aria-describedby={fieldError() ? `${domId}-field-error` : undefined}
            data-part="file-dialog-path"
            onInput={(v) => { setFieldText(v); setFieldError(null); }}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.isComposing) return;
              // Not the form around the picker: Enter here goes to the path.
              e.preventDefault();
              void go(fieldText().trim(), { fromField: true });
            }}
          />
        </div>
        <Show when={fieldError()}>
          {(m) => <p class="m-0 text-xs text-bad-text" role="alert" id={`${domId}-field-error`}>{m()}</p>}
        </Show>
        <nav aria-label={ft("dialog.location")}>
          <ol class={CRUMBS}>
            <For each={crumbs()}>
              {(c, i) => (
                <li class="flex items-center gap-[2px]">
                  <Show when={i() > 0}><Glyph name="chevron-right" class={CRUMB_SEP} /></Show>
                  {/* The top's path is "": a crumb, though falsy; only the collapsed middle (null) is text. */}
                  <Show when={c.path !== null} fallback={<span class="px-1 text-muted">{c.label}</span>}>
                    <Button
                      emphasis="low"
                      aria-current={i() === crumbs().length - 1 ? "location" : undefined}
                      data-crumb={c.path ?? ""}
                      ref={(el: HTMLButtonElement) => {
                        contextMenu(el, () => menuOf({ open: { disabled: false }, typed: null, path: c.path ?? "" }, () => { void go(c.path ?? "", { focus: true }); }));
                      }}
                      onPress={() => { void go(c.path ?? "", { focus: true }); }}
                    >
                      {c.label}
                    </Button>
                  </Show>
                </li>
              )}
            </For>
          </ol>
        </nav>
        <div class={PLACE}>
          <Switch>
            <Match when={listing().status === "loading"}>
              <output class={PLACE_NOTE}>
                <Spinner />
                {(() => { const l = listing(); return l.status === "loading" && l.path !== "" ? ft("dialog.loading", { path: l.path }) : ft("dialog.loadingTop"); })()}
              </output>
            </Match>
            <Match when={(() => { const l = listing(); return l.status === "error" ? l : null; })()}>
              {(l) => (
                <div class="m-auto flex flex-col items-center gap-2 p-4">
                  <p class={cx(PLACE_ERROR, "m-0 p-0")} role="alert" data-part="file-dialog-error">{l().message}</p>
                  <InvestigateError surface="workspace" area="File dialog" message={l().message} details={{ Path: l().path }} />
                </div>
              )}
            </Match>
            <Match when={entries().length === 0}>
              <p class={PLACE_NOTE}>{result()?.path === "" ? ft("dialog.emptyTop") : ft("dialog.empty")}</p>
            </Match>
            <Match when={true}>
              <VirtualList
                ref={(el) => { list = el; }}
                label={ft("dialog.list")}
                tree={false}
                count={entries().length}
                density="regular"
                multiselect={false}
                typeahead={true}
                selected={highlight() === null ? [] : [highlight() ?? ""]}
                focusKey={focusKey()}
                scrollTo={undefined}
                domId={domId}
                row={(i) => { const e = entries()[i]; return e ? rowOf(e) : undefined; }}
                indexOfKey={(key) => { const i = entries().findIndex((e) => e.name === key); return i < 0 ? undefined : i; }}
                held={indexes}
                content={(i) => {
                  const e = entries()[i];
                  return (
                    <Show when={e}>
                      {(entry) => (
                        <>
                          <Show when={entry().kind === "file" && entry().size !== undefined}>
                            <span class={ROW_META}>{formatSize(entry().size ?? 0)}</span>
                          </Show>
                          <Show when={entry().modified}>{(ms) => <span class={cx(ROW_META, "min-inline-[6.5rem] text-end")}>{formatDate(ms())}</span>}</Show>
                        </>
                      )}
                    </Show>
                  );
                }}
                onRange={() => undefined}
                onSelect={(selected) => { setHighlight(selected[0] ?? null); }}
                onFocusKey={(key) => { setFocusKey(key); }}
                onActivate={(row) => { activate(row.index); }}
                onToggle={() => undefined}
                onMenu={(row, at, _via, from) => {
                  setRowMenu({ entries: entryMenu(row?.index ?? null), at, near: from ?? undefined });
                  setRowMenuOpen(true);
                }}
                onKey={(e) => {
                  const back = (e.key === "Backspace" && !e.altKey && !e.ctrlKey && !e.metaKey) || (e.key === "ArrowUp" && e.altKey);
                  if (back) up();
                  return back;
                }}
                onTypeaheadMiss={() => undefined}
              />
            </Match>
          </Switch>
        </div>
        <Show when={(result()?.more ?? 0) > 0}>
          <output class="m-0 block text-xs text-pending-text" data-part="file-dialog-more">{fcount("dialog.more", result()?.more ?? 0)}</output>
        </Show>
        <div class={FOOT}>
          <Checkbox class={HIDDEN} label={ft(props.mode === "folder" ? "dialog.hiddenFolders" : "dialog.hidden")} checked={showHidden()} data-action="file-dialog-hidden" onChange={setShowHidden} />
          <output class={STATUS} data-part="file-dialog-status">{status()}</output>
          <div class={ACTIONS}>
            <Button size="large" data-action="file-dialog-cancel" onPress={() => { props.onClose("button"); }}>{ft("dialog.cancel")}</Button>
            <Button size="large" tone="primary" disabled={!pick().ok} data-action="file-dialog-choose" onPress={choose}>
              {props.confirm ?? ft("dialog.choose")}
            </Button>
          </div>
        </div>
        <Show when={rowMenu()}>
          {(m) => (
            <Menu open={rowMenuOpen()} at={m().at} near={m().near} label={mt("menu.label")} data-menu="file-dialog" onClose={() => { setRowMenuOpen(false); }}>
              <MenuEntries entries={m().entries} />
            </Menu>
          )}
        </Show>
      </div>
    </Dialog>
  );
}
