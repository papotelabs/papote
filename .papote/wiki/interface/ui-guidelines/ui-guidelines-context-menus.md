# UI guidelines › Context menus

**Rule: the WebView's own context menu never shows; every surface with something to offer declares a shell menu**, so right-click looks and works the same everywhere. Part of [[UI component guidelines]].

## Native menu and keys

One window-level `contextmenu` listener ([contextMenuListener.ts](file:shell/src/ui/lib/contextMenuListener.ts)), started in [main.tsx](file:shell/src/main.tsx), also handles the **Menu key** and **Shift+F10**. Dev builds only: Shift+right-click gives the native menu (except in the terminal). On Windows, a mouse right-click on a misspelled word in a text field adds up to five suggestions and **Add to dictionary** ([spelling.ts](file:shell/src/ui/lib/spelling.ts), [spelling.rs](file:crates/papote-app/src/spelling.rs)); elsewhere every word is taken as spelled right.

In a menu: ↑ ↓ Home End move, Enter or Space picks, Escape closes; a submenu opens with →, Enter, Space or hover and closes with ← or Escape.

## Declaring a menu

`contextMenu(el, (facts) => entries)` in [contextMenu.ts](file:shell/src/ui/lib/contextMenu.ts). The function runs when the menu opens, outside any tracking scope. Facts: `target`, `via` (`"mouse"` or `"key"`), `at` (`{ x, y }`), `selection`.

| Entry | Fields |
|---|---|
| Action | `id` (its `data-menu-item`), `label`, `run`; optional `icon`, `keys`, `detail`, `danger`, `disabled`, `checked` |
| Submenu | `id`, `label`, `items`; optional `icon`, `disabled` |
| Separator | `"separator"` (`SEPARATOR`) |

`tidy()` drops doubled, leading and trailing separators and empty submenus. A component that draws its own Menu calls `preventDefault`; new code uses `contextMenu`. Labels go through the catalogues ([[UI guidelines › Text and i18n]]).

## Which menu wins

```mermaid
flowchart TD
  A[right-click, Menu key or Shift+F10] --> B[walk from the clicked element outwards]
  B --> C{declared menu returns items?}
  C -- yes --> Z[this menu wins]
  C -- "no (null or [])" --> D{input, textarea or contenteditable?}
  D -- yes --> E[edit menu]
  D -- no --> F{a with href?}
  F -- yes --> G[link menu]
  F -- no --> H[parent element]
  H --> C
  E --> Z
  G --> Z
```

- The innermost element that returns items wins; `null` or `[]` passes the click outwards ([menuResolve.ts](file:shell/src/ui/lib/menuResolve.ts)).
- `data-menu-owns-fields` on a host removes its text fields' edit menu (the terminal needs it).
- Selected text outside a field gets **Copy** first (and **Select all** inside `data-select-scope`), then the found menu. `data-no-selection-copy` turns it off (the secret card's value).
- One menu at a time ([ContextMenuHost.tsx](file:shell/src/ui/lib/ContextMenuHost.tsx)).

## Defaults

- **Edit menu** ([textMenu.ts](file:shell/src/ui/lib/textMenu.ts)): Undo, Redo | Cut, Copy, Paste | Select all. Items that do not apply are greyed, not hidden; password fields never allow Cut or Copy.
- **Link menu:** Open link, Copy link (`data-link` if set, else `href`).
- A clipboard failure shows a toast.
- **Prepared conversations:** a place's presets show as a wand-icon block (`WandGlyph` in [wandIcon.tsx](file:shell/src/ui/lib/wandIcon.tsx), ids `prepared.<plugin>.<entry id>`, from [preparedMenu.ts](file:shell/src/state/preparedMenu.ts)); one with missing facts is `disabled` with a `detail`.

## Per surface

Each surface offers its buttons' actions plus copy items. Menus are built in [dockMenus.ts](file:shell/src/ui/dock/dockMenus.ts), [frameMenus.ts](file:shell/src/ui/frame/frameMenus.ts), [cardMenus.ts](file:shell/src/ui/cards/cardMenus.ts), [settingsMenus.ts](file:shell/src/ui/settings/settingsMenus.ts), [fileDialogMenu.ts](file:shell/src/ui/lib/fileDialogMenu.ts), [editorMenus.ts](file:shell/src/editor/editorMenus.ts) and [paneMenu.ts](file:shell/src/ui/plugins/paneMenu.ts); read those files for the exact items. A plugin's `shell.menu` items reach only the places its manifest names.

**A conversation's menu** (right-click on its row, its `⋯` menu, the open conversation's header) adds the items of place `conversation/item` ([[Plugin system › Core slots#Menu places]]): one list from [conversationPluginItems.ts](file:shell/src/state/conversationPluginItems.ts), drawn by [PluginItems.tsx](file:shell/src/ui/dock/PluginItems.tsx) in the row and `⋯` menus after the items that lead somewhere (Open, Open in full view, the worktree, Move), each plugin group under a line, and given as data to the header's menu in [dockMenus.ts](file:shell/src/ui/dock/dockMenus.ts). The plugins are those of the conversation's own workspace, whatever workspace the page shows (Home lists them all). Nothing is drawn, no line either, when no plugin lends an item, for a conversation outside any workspace, or when several conversations are selected. Picking one runs it through `runMenuItem` ([shellMenu.ts](file:shell/src/state/shellMenu.ts)): a route it answers is followed, a failure is a toast signed by the plugin. **Built 2026-12-26.**
