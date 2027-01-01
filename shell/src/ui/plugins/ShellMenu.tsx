// The shell's `shell.menu` (wiki: Plugin manifest, "shell.menu"): the items every plugin lends
// the place a menu opened on, one block per plugin headed by its name (the owner's first), groups
// split by a line. An item runs its command or handler; a submenu item opens `core:viewers` or
// its handler's list beside it. The shell's own items for the place (a header tab's Move left,
// Move right, Hide tab) come first, without a head. A block's prepared presets come last in it,
// under a line, the person's own in a block of their own, last (wiki: Prepared conversations); a
// wand's list (`only: "prepared"`) holds the presets alone, then Configure…, which opens Settings ›
// Prepared conversations. The New menu's list, read and empty, stays open with a line saying so
// and Configure…; any other menu with nothing to show closes. Opaque, above the page; Escape, a
// press outside, Tab or picking an item closes it and gives the focus back (overlay.ts).

import { cx } from "../lib/native";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, createUniqueId, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import { keyLabel, onMac } from "../../plugins/keys";
import { menuBlocks, usePlugins, workFacts, type MenuItem } from "../../state/plugins";
import { NEW_MENU, menuSections, needsOf, newMenuDetail, presetsAt, wandDetail, type PresetItem } from "../../state/preparedMenu";
import { usePresets } from "../../state/preparedPresets";
import { runPreset, selectionInTab } from "../../state/preparedStart";
import { prt } from "../../state/preparedStrings";
import { scv } from "../../state/secretConvStrings";
import { pst } from "../../state/preparedSettingsStrings";
import { navigate, settingsHref } from "../../state/router";
import { closeShellMenu, handlerSubmenu, menuRequest, runMenuItem, viewerSubmenu, type MenuRequest, type ShellMenuItem, type SubItem } from "../../state/shellMenu";
import { messageOf } from "../../state/client";
import { MenuDivider, MenuItem as Item } from "../lib";
import { MENU } from "../lib/Menu";
import { MENU_ITEMS as ITEMS, boxOf, menuKeys, useOverlay, usePosition } from "../lib/overlay";
import { POP_LABEL, POP_LABEL_ERROR } from "../dock/look";

export function ShellMenuHost() {
  return <Show when={menuRequest()} keyed>{(r) => <ShellMenu request={r} />}</Show>;
}

function ShellMenu(props: { request: MenuRequest }) {
  const plugins = usePlugins(() => props.request.workspace);
  const presetList = usePresets(() => props.request.workspace);
  const wandOnly = () => props.request.only === "prepared";
  const blocks = createMemo(() => {
    if (wandOnly()) return [];
    const data = plugins().data;
    return menuBlocks(data, props.request.place, props.request.context, workFacts(data).file, props.request.owner);
  });
  const presets = createMemo(() => {
    const data = plugins().data;
    const r = props.request;
    return presetsAt(presetList(), data, { workspace: r.workspace, place: r.place, context: r.context, file: workFacts(data).file });
  });
  const sections = createMemo(() => menuSections(blocks(), presets(), props.request.owner));
  const [panel, setPanel] = createSignal<HTMLElement>();
  const [sub, setSub] = createSignal<{ item: MenuItem; anchor: HTMLElement } | null>(null);
  const open = () => true;
  useOverlay({
    open,
    panel,
    anchor: () => undefined,
    close: () => { closeShellMenu(); },
    focusIn: (p) => { (p.querySelector<HTMLElement>(ITEMS) ?? p).focus(); },
  });
  const pos = usePosition(open, panel, () => ({ left: props.request.at.x, top: props.request.at.y, width: 0, height: 0 }), () => "bottom-start", 2);
  const shell = () => (wandOnly() ? [] : (props.request.shellItems ?? []));
  /** The shell's own items of a wand's list, above its presets (the New menu's New conversation and New secret conversation). */
  const own = () => (wandOnly() ? (props.request.newItems ?? []) : []);
  /** Whether the wand's list holds the place's presets: not when its button is switched off. */
  const withPresets = () => wandOnly() && props.request.noPrepared !== true;
  const loading = () => (wandOnly() && !withPresets() ? false : plugins().status === "loading" || presetList() === undefined);
  /** The New menu's list, read and empty: it stays open to say so and offer Configure…. */
  const emptyNew = () => withPresets() && props.request.place === NEW_MENU && !loading() && presets().length === 0;
  // Any other menu with nothing to show once the plugins and presets are read closes.
  createEffect(() => {
    if (!loading() && sections().length === 0 && shell().length === 0 && own().length === 0 && !emptyNew()) closeShellMenu();
  });
  // Read after the menu took the focus, the empty New menu hands it to Configure….
  createEffect(() => {
    const p = panel();
    const at = document.activeElement;
    if (!emptyNew() || !p || (at !== p && p.contains(at))) return;
    p.querySelector<HTMLElement>(ITEMS)?.focus();
  });
  const noneId = createUniqueId();
  const runShell = (item: ShellMenuItem) => {
    closeShellMenu();
    item.run();
  };
  const pick = (item: MenuItem, el: HTMLElement) => {
    if (item.entry.submenu !== undefined) {
      setSub({ item, anchor: el });
      return;
    }
    const r = props.request;
    closeShellMenu();
    void runMenuItem(r, item);
  };
  // `papote.selection`, read as the menu opens: its focus does not move the selection, a later
  // press in the page might. `papote.file`, read at the pick, in the menu's workspace only.
  const selection = selectionInTab();
  const pickPreset = (item: PresetItem) => {
    if (item.missing.length > 0) return;
    const r = props.request;
    const file = workFacts(plugins().data, r.workspace).file;
    closeShellMenu();
    void runPreset({
      workspace: r.workspace,
      place: r.place,
      context: r.context,
      ...(selection === undefined ? {} : { selection }),
      ...(file === null ? {} : { file }),
      ...(r.onStarted ? { onStarted: r.onStarted } : {}),
    }, item);
  };
  /** A preset's second line in a wand's list: the New menu says how it starts. */
  const listDetail = (item: PresetItem) => (props.request.place === NEW_MENU ? newMenuDetail(item) : wandDetail(item));
  // The wand's list ends with the way to its settings, in the menu's workspace.
  const configure = () => {
    const workspace = props.request.workspace;
    closeShellMenu();
    navigate(settingsHref("workspace/prepared-conversations", workspace));
  };
  const mac = onMac();
  return (
    <Portal>
      <div
        ref={setPanel}
        class={`${MENU} shell-menu`}
        role="menu"
        aria-label={wandOnly() ? (own().length > 0 ? scv("menu.label") : prt("wand.head")) : "Actions"}
        aria-describedby={emptyNew() ? noneId : undefined}
        tabindex="-1"
        data-overlay="menu"
        data-menu-place={props.request.place}
        data-menu-only={props.request.only}
        style={{ left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
        onKeyDown={(e) => { menuKeys(e, closeShellMenu); }}
      >
        <Show when={shell().length > 0}>
          <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label="Papote" data-menu-plugin="shell">
            <For each={shell()}>
              {(item) => (
                <Item
                  label={item.label}
                  icon={item.icon}
                  keys={item.keys}
                  disabled={item.disabled === true}
                  data-menu-item={`shell.${item.id}`}
                  onSelect={() => { runShell(item); }}
                />
              )}
            </For>
          </fieldset>
        </Show>
        {/* Read and still empty, the menu closes (the effects above), but the New menu's list. */}
        <Show when={own().length > 0}>
          <For each={own()}>
            {(item) => (
              <Item
                label={item.label}
                icon={item.icon}
                detail={item.detail}
                class={item.tone === "warning" ? "text-pending-text" : undefined}
                disabled={item.disabled === true}
                data-menu-item={`shell.${item.id}`}
                onSelect={() => { runShell(item); }}
              />
            )}
          </For>
          <Show when={withPresets()}><MenuDivider /></Show>
        </Show>
        <Show when={loading() && sections().length === 0 && shell().length === 0}>
          <output class={cx(POP_LABEL, "block")}>Loading…</output>
        </Show>
        <Show when={withPresets() && (presets().length > 0 || emptyNew())}>
          <p class={POP_LABEL} aria-hidden="true">{prt("wand.head")}</p>
          <For each={presets()}>
            {(item) => <PresetEntry item={item} detail={listDetail(item)} onPick={pickPreset} />}
          </For>
          <Show when={emptyNew()}>
            <p id={noneId} class="px-2 py-1 text-sm text-muted" data-part="prepared-none">{prt("new.none")}</p>
          </Show>
          <MenuDivider />
          <Item
            label={props.request.place === NEW_MENU ? prt("new.configure") : pst("configure")}
            icon="settings"
            data-menu-item="prepared.configure"
            onSelect={() => { configure(); }}
          />
        </Show>
        <For each={wandOnly() ? [] : sections()}>
          {(block, b) => (
            <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={block.name} data-menu-plugin={block.key}>
              <Show when={b() > 0 || shell().length > 0}><MenuDivider /></Show>
              <p class={POP_LABEL} aria-hidden="true">{block.name}</p>
              <For each={block.groups}>
                {(group, g) => (
                  <>
                    <Show when={g() > 0}><MenuDivider /></Show>
                    <For each={group}>
                      {(item) => (
                        <Item
                          label={item.title}
                          icon={item.icon ?? undefined}
                          danger={item.entry.danger}
                          keys={item.keys[0] ? keyLabel(item.keys[0], mac) : undefined}
                          submenu={item.entry.submenu !== undefined ? { open: sub()?.item === item } : undefined}
                          data-menu-item={`${item.plugin.id}.${item.entry.id}`}
                          onSelect={(el) => { pick(item, el); }}
                        />
                      )}
                    </For>
                  </>
                )}
              </For>
              <Show when={block.presets.length > 0}>
                <Show when={block.groups.length > 0}><MenuDivider /></Show>
                <For each={block.presets}>
                  {(item) => <PresetEntry item={item} detail={needsOf(item)} onPick={pickPreset} />}
                </For>
              </Show>
            </fieldset>
          )}
        </For>
      </div>
      <Show when={sub()} keyed>
        {(s) => <Submenu request={props.request} item={s.item} anchor={s.anchor} onClose={() => { setSub(null); }} />}
      </Show>
    </Portal>
  );
}

/** A preset's item: the wand (or its own icon), disabled with what it needs while the place lacks a fact. */
function PresetEntry(props: { item: PresetItem; detail: string | undefined; onPick: (item: PresetItem) => void }) {
  return (
    <Item
      label={props.item.preset.title}
      icon={props.item.icon}
      detail={props.detail}
      disabled={props.item.missing.length > 0}
      data-menu-item={props.item.id}
      data-prepared=""
      onSelect={() => { props.onPick(props.item); }}
    />
  );
}

type SubState = { kind: "loading" } | { kind: "ready"; items: SubItem[] } | { kind: "failed"; reason: string };

/** A submenu beside its item: `core:viewers`, or the list its handler answers. ← or Escape closes it. */
function Submenu(props: { request: MenuRequest; item: MenuItem; anchor: HTMLElement; onClose: () => void }) {
  const plugins = usePlugins(() => props.request.workspace);
  const [state, setState] = createSignal<SubState>({ kind: "loading" });
  onMount(() => {
    if (props.item.entry.submenu === "core:viewers") {
      setState({ kind: "ready", items: viewerSubmenu(plugins().data, props.request) });
      return;
    }
    handlerSubmenu(props.request, props.item).then(
      (items) => { setState({ kind: "ready", items }); },
      (error: unknown) => { setState({ kind: "failed", reason: messageOf(error) }); },
    );
  });
  const [panel, setPanel] = createSignal<HTMLElement>();
  const open = () => true;
  useOverlay({ open, panel, anchor: () => props.anchor, close: () => { props.onClose(); }, focusIn: (p) => { (p.querySelector<HTMLElement>(ITEMS) ?? p).focus(); } });
  const pos = usePosition(open, panel, () => boxOf(props.anchor), () => "right-start", 0);
  const choose = (s: SubItem) => {
    if (!s.run) return;
    const run = s.run;
    closeShellMenu();
    run();
  };
  return (
    <div
      ref={setPanel}
      class={`${MENU} shell-menu`}
      role="menu"
      aria-label={props.item.title}
      tabindex="-1"
      data-overlay="menu"
      data-submenu={`${props.item.plugin.id}.${props.item.entry.id}`}
      style={{ left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          props.onClose();
          props.anchor.focus();
          return;
        }
        menuKeys(e, props.onClose);
      }}
    >
      <Switch>
        <Match when={state().kind === "loading"}>
          <output class={cx(POP_LABEL, "block")}>Loading…</output>
        </Match>
        <Match when={(() => { const s = state(); return s.kind === "failed" ? s : null; })()}>
          {(s) => <p class={POP_LABEL_ERROR} role="alert">{s().reason}</p>}
        </Match>
        <Match when={(() => { const s = state(); return s.kind === "ready" ? s.items : null; })()}>
          {(items) => (
            <Show when={items().length > 0} fallback={<p class={POP_LABEL}>Nothing to choose</p>}>
              <For each={items()}>
                {(s) => (
                  <Item
                    label={s.title}
                    icon={s.icon ?? undefined}
                    disabled={s.run === null}
                    data-submenu-item={s.key}
                    onSelect={() => { choose(s); }}
                  />
                )}
              </For>
            </Show>
          )}
        </Match>
      </Switch>
    </div>
  );
}
