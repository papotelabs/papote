# Diff widget

**`ui-diff` is a rich widget drawn by the app shell: two sides compared on `@codemirror/merge`, side by side or inline, read-only or resolving into a live buffer.** Used by Git (a file against a commit), by Files' compare (mine against the disk) and by the tool card's **Diff** button ([[Files plugin#`files.edit`]]). It takes `view.command` as `ui-code-editor` does, and a tab that holds one fills as with the editor ([[Code editor widget]]).

Code: `shell/src/editor/{DiffView.tsx,diffEditors.ts,diffSides.ts,diffLook.ts}`; the contract `packages/plugin/src/diff.ts` (`DiffProps`, `DiffEvents`, `DiffCommands`, `DIFF_COMMANDS`, and `WidgetCommands` / `CommandTag`, so `view.command` takes either widget). Package: `@codemirror/merge`. Tests: `shell/test/editorSync.test.ts`, `packages/plugin/test/editor.test.ts`.

## Props
| Prop | Meaning |
|---|---|
| `path`, `language` | As the editor |
| `layout` | `split` or `inline`. Left out, it follows the diff's own box: `split` at the `regular` width (48rem) or more, `inline` under it |
| `a`, `b` | The two sides. `{ label, doc }` is a document an editor of the same view opened (`no-doc` when the store has none, with **Try again**); `{ label, source, args? }` is read once with `<source>.open` (`args`) and `.read` (`args` plus `version`, `from`, `to`), read-only (Git answers for `{ path, ref }`) |
| `mode` | `view`, or `resolve` (side `b` must be a `doc`) |
| `whitespace` | How the lines are compared, as Git's options do; the text shown is always the sides' own. `all` (left out, or any other value): every difference counts; `ignore-cr-at-eol`: a carriage return before a line break does not (`git diff --ignore-cr-at-eol`); `ignore-change`: a run of whitespace equals any other run, and whitespace at the end of a line is ignored (`-b`); `ignore-all`: whitespace is ignored wherever it stands (`-w`). Lines that differ only in what the option ignores are not changes: no hunk, no count. In `resolve`, **Use a** and **Use b** still copy the lines whole. Changing it draws the diff again |

A binary side fails `binary`; both sides together over 2 MB (UTF-16 units, as CodeMirror counts; `DIFF_MAX_CHARS`) fail `too-large`, drawn as "too large to compare here". A failure is drawn in place and sent as `error` once.

## Drawing
`split` is `MergeView`, with unchanged stretches folded in `view` mode; `inline` is `unifiedMergeView` on b, a's lines above each change. Each side's label heads its column; inline, a legend reads "− a" "+ b".

**The bar**, between the heads and the text (`role="toolbar"`): "Change n of m", "m changes" or "No changes" (a live status), **Previous** and **Next** (also F7 and Shift F7 in the text, wrapping), and in `resolve` **Use a** and **Use b**, named by the labels ("Use On disk", "Use Yours"), for the change at hand: the one last moved to, or the one b's cursor is in. One bar rather than per-hunk buttons, because `@codemirror/merge`'s own per-chunk controls answer the mouse only.

## Resolve mode
What is typed in b goes to its document (one history: Ctrl Z in the diff undoes the document's last step), and what changes in the document comes back. **Use a** puts a's lines in b; **Use b** copies b's lines into the diff's copy of a; either way the change goes and `hunk { index, action }` is sent. Side a is a copy taken when the diff is drawn: a later `rebase` does not move it. In `view` mode a side that is a document follows the buffer live.

## Events and commands
Events: `hunks { count }` on the first diff and whenever the count changes; `hunk { index, action }` in `resolve`; `error`. Commands: `next-hunk`, `previous-hunk` (they move to the change and take the focus only under the focus rule of [[Remote rendering#Menus, keys and focus]]; the person's F7 and the bar's **Previous** and **Next** do focus the side), `use-all { side }` (settles every change in one step and sends `hunks` only; outside `resolve` it is refused with `error { code: "bad-mode" }`). Commands sent before the text is drawn wait. The diff is computed in the shell.
