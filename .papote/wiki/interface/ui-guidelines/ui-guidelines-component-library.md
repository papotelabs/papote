# UI guidelines › Component library

**Rule: the shell draws its UI only with the components of `shell/src/ui/lib/`, the same drawing plugin views get through the contract** ([components.ts](file:packages/plugin/src/components.ts)). Screens then look and behave alike (focus, keys, ARIA), and a fix reaches both. Part of [[UI component guidelines]].

- **A missing component is added to the contract, not drawn by hand:** an entry in `ComponentProps` ([components.ts](file:packages/plugin/src/components.ts)), `ComponentEvents` ([componentEvents.ts](file:packages/plugin/src/componentEvents.ts)) and `COMPONENTS` ([componentSpecs.ts](file:packages/plugin/src/componentSpecs.ts)), its drawing in `shell/src/ui/lib/`, its bridge in `shell/src/ui/plugins/`, and tests. [Slider.tsx](file:shell/src/ui/lib/Slider.tsx) is the bare track; the contract's `ui-slider` and `ui-range-slider` are drawn by [SliderFields.tsx](file:shell/src/ui/lib/SliderFields.tsx) and bridged in [RemoteForms.tsx](file:shell/src/ui/plugins/RemoteForms.tsx).
- **The library** is [index.ts](file:shell/src/ui/lib/index.ts): controls, navigation, overlays, layout and text, data display, charts, git views, splitting, `FileDialog` / `PathField` (strings in [fileStrings.ts](file:shell/src/ui/lib/fileStrings.ts)), lists.
- **Lint enforces it:** [eslint.config.js](file:shell/eslint.config.js) errors on a raw `<button>`, `<input>`, `<select>`, `<textarea>` or `<dialog>` in `src/ui/**/*.tsx`. `src/ui/lib/**` is exempt, and so is [Palette.tsx](file:shell/src/ui/keys/Palette.tsx) (list `NOT_MIGRATED`): remove a file from it once migrated.

## SelectList (shell-only)

[SelectList.tsx](file:shell/src/ui/lib/SelectList.tsx) is not in the contract; plugins use `ui-list` or `ui-item-list` (which the shell draws with it). It lists rows the caller draws, flat or grouped, and is not virtual (`VirtualList` is the long list's).

- Click selects; Ctrl/Cmd+click toggles; Shift+click ranges; ↑ ↓ Home End Page Up/Down move focus; Space toggles; Ctrl/Cmd+A selects all; Escape clears.
- `onActivate` (Enter, double-click) and `onMenu` (right-click, Menu key, Shift+F10) are apart from selection.
- Optional and off by default: sorting (`sortOptions`), pages (`pageSize`), and moving rows (`onReorder`; the caller applies the move, `applyMove` computes it).
- Used by the dock's conversation list, All tabs ([AllTabs.tsx](file:shell/src/ui/frame/AllTabs.tsx)) and `ui-item-list`.

## Drag to reorder

One pointer-driven behaviour in [rowDrag.ts](file:shell/src/ui/lib/rowDrag.ts) (with [dragGhost.ts](file:shell/src/ui/lib/dragGhost.ts)): a floating copy follows the pointer, a line marks the drop, Escape cancels, a press moving a few pixels stays a click, and the list scrolls at its edge. It uses pointer events, not native HTML drag and drop, because the desktop app's webview takes native drags. Keyboard: Alt+↑/↓ in a list, Ctrl+Shift+←/→ in `Tabs`. Used by `SelectList`, the header tabs ([HeaderTabs.tsx](file:shell/src/ui/frame/HeaderTabs.tsx)) and [Tabs.tsx](file:shell/src/ui/lib/Tabs.tsx).
