# Changelog

All notable changes to the Files plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- The image preview can be zoomed, panned, fitted and maximised (`ui-image` with `zoom`).
- **Search in all files** highlights the matches in each line of the results. A line whose first match would fall out of view in a narrow side is shown cut before it, starting with “…”. The Files tab's `search.file` answers each line's matches as `ranges` (UTF-16 columns of the text sent, at most 100 a line, none past the cut of a long line, none for an empty match); the agent's `files.search` answer is unchanged. No new permission.

### Changed

- An instruction text too large to show says its limit in MB (4 MB, 1 KB being 1,024 bytes), as the rest of Papote writes sizes.
- The Files tab comes back as you left it after a tab switch, a reload or a restart, for each root (the workspace folder or a worktree) apart: each file's cursor, selection and scroll (Text) or scroll (Rendered), Text or Rendered for each Markdown file and Code or Preview for each SVG, the side shown (Explorer or Search), the search's query, Match case and Regular expression (the search runs again; its results are not kept), the folders open in the tree and its selected row, the recent searches, Back and Forward's trail, the splitter's width, an image's zoom and a PDF's page, and New file, New folder or Rename or move with the path half typed. A file with unsaved edits the shell kept over a restart gets its tab and its Unsaved dot back at once, Close asks again, and a rename or move of it is refused; **Don't save** on such a file gone from disk drops the kept copy, so it does not come back. The Save changes question is not kept.

### Fixed

- **Search in all files** found nothing in a large folder when `rg` was not granted: Files' own search listed the whole folder before reading any file, so the tab's time ran out first and it said "No match". It now reads each file as it finds it, so a search cut at its time lists what it found; and a search cut before it found anything says so, with the reason (searched without rg), instead of "No match". The `search.run` answer's `searchedWith` is read by the tab. No new permission.
- **Search in all files:** a click on a file's row shows or hides its matching lines, as Enter and → do; only its chevron did.
- **Search in all files:** the start page, "No match" and its **Turn off Match case** are compact, so their words, their button and the recent searches stay in view in a short results pane; **Search as plain text** is drawn as a button.
- **Search in all files:** a file whose lines cannot be read no longer turns the count into "Search failed": the count stays, and a note under it names the file, with **Search again**.
- **Search in all files:** a result whose file was deleted or moved (from the Explorer, or found gone when its lines are asked or it is opened) leaves the list, the count follows, and a note says so with **Search again**. Opening such a file says "Could not open src/two.js: it is no longer on disk (deleted or moved)", naming it once, with **Close**.
- **A narrow window** (the tab under 40rem) no longer stacks the Explorer or Search over the file, leaving each a strip: they take turns, as a tab's pane and its page do. Opening a file (from the tree, a search result, Go to file, a link) shows its page, with **Back to Explorer** or **Back to Search** above it; selecting, opening a folder, searching and the row menu stay in the list; no file open shows the list. Widening shows both again, with the file, the search and unsaved text as they were.
- **Settings:** Respect .gitignore, Largest file the editor opens, and the agent's read and one-file search limits have a help line.
- **Go to symbol in workspace** (Ctrl T) opens with an empty field, the `#` implied: the `#` it held opened selected, so the first letter typed replaced it and the dialog became Go to file. A `#` typed in Go to file still searches symbols.
- **A file with unsaved edits deleted or moved on disk** keeps its editor, its text and its Unsaved mark, and a strip says it was deleted, with **Save again** and **Discard and close**; closing its tab asks to save. Save (Ctrl S, Save again, the close dialog's Save) writes the file back as it was opened, then the edits; auto save leaves it alone. The strip stays through a Markdown file's Text and Rendered (which says the file is no longer on disk and keeps the switch), and a clash with the disk shown before the deletion comes back with the file. A Files tab opened again on such a file (after another workspace tab) shows the kept edits instead of "Could not open … file not found". The new handler `editor.recreate` never writes over an entry. No new permission.
- **New file** or **New folder** with a name longer than the disk takes says the name is too long, quoting its start, instead of "file not found" and the whole path. A name only some disks take (accents, other scripts) is left to the disk. A file made with content that fails to write no longer leaves an empty file behind.
- **Compare** (a clash with the disk) takes the height its column gives it beside the editor, its lines scrolling inside, instead of spilling under the editor.
- An empty workspace folder says "Nothing here yet." over the tree, with **New file** and **New folder**.
- **Rendered** (and an SVG's **Preview**) with unsaved edits has **Save**, and Ctrl S saves there: the file is saved in Text, then shown Rendered again with the saved text.
- A broken image or PDF no longer says "could not be shown" twice: under the shell's own words, the line says the file may be damaged and what to do, not a retry that cannot help.
- An empty Markdown file, Rendered, says it is empty, with a button to write in it as Text, instead of a blank pane.
- A file over **Largest file the editor opens** says so under its path (its size, the limit and the setting's name), and in a toast once; it had only a Read-only mark.

## [0.15.9] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.15.8] - 2026-12-29

### Changed

- **Search in all files** (Ctrl Shift F) searches as you type, 300 ms after the last key (Enter at once); emptying the field, its clear button or Escape clears the results and the count at once. **Match case** and **Regular expression** are toggles beside the field (Alt C, Alt R outside macOS). A summary row holds the count, **Collapse all** and **Search again**. A file row shows its name first, then its folder, cut at its start. The side says what happened: a start page with this session's last five searches, no match (with **Turn off Match case**), an invalid regular expression on the field (with **Search as plain text**, the last results kept, dimmed), files not listed or a search stopped at its time limit, and a failure with **Try again**. While a search runs, the last results stay, dimmed. Find references' rows get the same look. No new permission.
- **Find references** (Shift F12) now lists its results in the Search tab, under a “References to …” header with **Back to search**; a row opens the file at that line. The References and Outline tabs of the side are gone. The header now sits right under the Explorer | Search tabs.
- **One click opens a file** in the file list. Ctrl+click and Shift+click only select, the arrow keys move the selection and Enter opens it; a folder still opens and closes as before.
- The file list’s header is titled **Files** and has **New file** and **New folder** buttons again: they create in the selected folder, else in the selected file’s folder, else at the top, through the same dialogs as a row’s right-click menu. In a narrow side the buttons move under the title rather than cut it.
- An empty Markdown file opens as **Text**, ready to type in, unless you chose Rendered for that file.
- **Go to file** (Ctrl P) no longer counts the files it does not list before you type.
- **Auto save is on by default:** a file is saved a second after you stop typing (the setting **Auto save**, now *After a delay*). **If you had chosen *Off*, choose it again after the update:** *Off* was the default until now, and a choice equal to the default is not stored, so it cannot be told from one never made. *When the editor loses focus*, if you had chosen it, is kept; so is *Off* once you choose it again. It is still the same save as Ctrl S, without the “Saved” toast: a read-only file, or one in a clash with the disk, is not saved, a file changed on disk is never overwritten, and a save that was refused is not tried again until the next change. No new permission.
- **A save that waits is no longer dropped:** with *After a delay*, going to another file, switching to **Rendered** (or an SVG’s **Preview**), closing the tab, switching to another worktree or moving the focus out of the editor before the delay is up saves at once, in the file and the root it was typed in. The tab waits for the save to end (three seconds at most) before it shows the other file, so the unsaved mark is right, and Rendered draws what was just saved. Closing a tab no longer asks about edits the save has just written: it waits for that save to end, and still asks when the save was refused or failed. A save whose end is never told (the file had changed on disk, the change was merged in, and your own edits were undone meanwhile) is given up after twenty seconds: the tab then closes when nothing is unsaved and asks otherwise, and the file is saved by itself again. Unsaved edits found when the Files tab is opened again are saved after the delay. A save started with Ctrl S is waited for in the same way.
- **Largest file the editor opens** is now 20 MB by default (it was 10 MB); a value you set yourself is kept. It still goes up to 32 MB.
- Rebuilt for Papote 0.2.0.

### Added

- **Open tabs come back after a reload:** the files open in tabs, their order and the one shown are kept per workspace and per folder shown (the workspace’s, or a conversation’s worktree). A file named in the address is the one shown; a file that no longer exists is left out without a message. Only paths are kept, never a file’s text nor unsaved edits. No new permission.
- **File list settings and Reveal open file:** the file list’s header has a cog menu to hide ignored files and hidden (dot) files (both shown by default; the choice is kept across sessions) and a target button that selects the open file in the tree, opening its folders. No new permission.
- **Wrap lines:** a button in the header of the open file (a text file in the editor) turns soft line wrapping on and off. It changes only how the text is shown, never the file. Off by default; the choice is kept for every file and across sessions. No new permission.

- **The instructions a reply was sent, read-only:** Papote can open in the Files tab the exact text of an instruction file, or of the whole instruction set, that a reply’s model call was given (from the reply’s **Instructions**), whatever the file on disk says now. It opens in a tab of its own, named by the file and the day (“rules.md · sent Dec 20, 2026”, “Whole instructions sent”), marked **Read-only**, as Text or Rendered: nothing to save, no path to copy, nothing read from the disk. A reply made before Papote kept these texts says so. No new permission.
  - For developers: the shell hands the text with the handler `sent.keep { fingerprint, text }` (`text: null` when Papote kept none) and opens `/w/<ws>/files?sent=<fingerprint>&name=<file>&at=<ms>` (`name` left out for the whole instruction set); the tab asks `sent.info`, and the editor `sent.open` and `sent.read`. Files keeps the last 32 such texts (16 MiB at most) in its own data folder.

- Two editor slots, `files.editor.completion` and `files.editor.signature`: code completion (Ctrl Space, as you type, on `.` `:` `<` `"` `'` `/` `@`) and signature help (on `(` and `,`, Ctrl Shift Space) from other plugins, in the code editor and in the working-copy side of a diff.
- Two more editor slots, `files.editor.rename` and `files.editor.actions`: **Rename symbol** (F2, or the editor’s menu) with an input over the symbol, and quick fixes and refactorings (a lightbulb in the gutter, Ctrl ., the menu’s **Quick fix…** and **Refactor…**) from other plugins. The edits to the file shown go into its buffer as one undo step; those to other files go into their open tab or are written to disk, with a toast naming the files, **Undo** when all were written, and what failed.
- Two more editor slots, `files.editor.symbols` and `files.editor.highlights`, and a data slot `files.symbols`: **breadcrumbs** above the code (the symbol path at the cursor, each crumb a list of its siblings), **Go to symbol in file** (Ctrl Shift O) and an **Outline** side that follows the cursor, the other uses of the symbol under the cursor marked (reads and writes tinted differently), and **Go to symbol in workspace** (Ctrl T, or `#` in Ctrl P). **Back** and **Forward** (Alt Left, Alt Right, the mouse’s back and forward buttons) walk through the places you visited, across files.
- Three more editor slots: `files.editor.format` (**Format document**, Shift Alt F, and **Format selection**, Ctrl K Ctrl F or the editor’s menu: one undo step), `files.editor.inlay-hints` (small labels drawn in the code, such as a variable’s type; the new setting **Inlay hints**, on by default, and Ctrl Alt held shows them while it is off) and `files.editor.folding` (a fold gutter, Ctrl Shift [ and ], Ctrl K Ctrl 0 and Ctrl K Ctrl J for all; the language’s own syntax folds when no plugin answers). Inlay hints also show in the working-copy side of a diff.
- A backend handler, `editor.applyEdits`, which writes such edits to files the editor does not hold open (refused outside the folder, in `.git`, through a link, or when the file changed since).
- PDF documents in the Files tab; no new permission.
  - **PDFs open as a document:** a PDF up to 64 MB opens with its pages one under another, to scroll, and a line of facts (“PDF document · 12 pages · 1.4 MB”). View and scroll only: no editor, no Save. A change on disk shows the new document. A password-protected PDF, or one that cannot be read, says so; a larger one keeps the binary file’s sentence and says why it is not shown.
  - The type is read from the file’s first bytes (`%PDF-`), never from its name; a `.pdf` has its own icon in the tree and in `file:` links. The agent’s `read` is unchanged: it refuses a binary file as before, and never gives `file.pdf`’s slices.
  - For developers: the handler `file.pdf { path, offset, length }` answers `{ data, size }`, one slice of at most 2 MiB, for `ui-pdf`; the whole file is never read at once. `file.info` adds `pdf` and `version` for a PDF.

### Fixed

- In a narrow pane, the open file’s **wand** no longer drops alone onto a row of its own under the header’s buttons: it stays beside the **Text | Rendered** (or **Code | Preview**) switch, or beside **Save** when there is none.
- **Go to file** puts the cursor in its field each time it opens, not on the dialog’s close button.
- **Format on save keeps the cursor by its text:** when the save chain (a formatter) rewrites the line you are on, the cursor no longer goes to the start of that line, and a character typed while the save runs no longer lands on the next line: the editor is given only the characters that changed, not whole lines. A cursor inside the very characters the formatter changed still moves to their start. A formatter that answers its text with Windows line endings (`\r\n`) changes no line by that: the file keeps its own endings, where a CRLF file could get a stray carriage return.
- **Edits typed while a save runs are no longer lost:** when you kept typing during a save (Ctrl S or auto save) and then went to another file, switched to **Rendered**, closed the tab or went to another worktree, the file was marked saved as soon as the older text was written; its tab closed without asking and what you had typed since was dropped. The unsaved mark now stays until those edits are on disk too. With auto save *After a delay* they are saved in their turn before the editor goes; otherwise closing the tab asks. With *When the editor loses focus*, leaving the editor while a save runs saves them a delay later, or at once when the file goes (they stayed unsaved until the focus left again). A second Ctrl S pressed while a save runs is waited for as well.
- **“Don’t save” means it:** closing a tab asks nothing while a save of its file is still being written (the question came after three seconds, and the write could still land after **Don’t save**), and no auto save starts while the question is open (*When the editor loses focus* saved as the dialog took the focus). This holds too when the save of newer edits follows the one closing waited for, and when **Rendered** is chosen just before or while the tab closes: the switch is dropped rather than end the wait after three seconds. After **Cancel**, a save that waited runs.
- **Save** and **Close** of a tab’s menu, the tab’s ×, Ctrl W and **Close the others** act on that tab’s file also right after the tab was picked, while the file shown before it is still being saved: Save saved the other file, the tab could close without its question, and **Don’t save** dropped the other file’s edits. Closing the tab of the file still shown, after another tab was picked while it is being saved, closes it once saved, or asks (it did nothing).
- Going to another worktree while a save is waited for no longer mixes the two: a file opened, a tab picked or **Rendered** chosen in that moment is shown in the worktree gone to, once the editor of the one left has gone, and the unsaved edits of the one left are kept (they could be dropped).
- The banner of a viewed worktree (“Worktree …”, above the file list) keeps a long name on one line, cut with an ellipsis instead of wrapped at a hyphen; the whole name shows in a tooltip and is read whole by assistive software. **Back to the main checkout** is now a bordered button, which lines up with the name when it sits under it.
- A large Markdown document shown **Rendered** no longer loses its end without saying so: its text is read a part after another, to its last line or until there is more than the rendering draws (512 KiB), which the rendering then says. A rename’s or a code action’s edits to a file over 1 MiB are worked out from its whole text, and refused for a file with a line over 1 MiB rather than put at the wrong place.
- A proposal’s text in a compare, or an instruction text a reply was sent, whose first line is over 1 MiB is read as a file is: that line cut at 1 MiB, at a whole character, and named (`cut` in the answer of `proposal.read` and `sent.read`), rather than answered whole.
- **A file with a very long line is no longer damaged by a save:** a file over 512 KB with a line over 1 MB (a minified bundle, a dump) opened for editing with that line cut short, and a save then wrote the edit at the wrong place in the file. Such a file now opens **Read-only**, and a toast says why. Files also refuses a save against such a file, and one that would give a line over 1 MB (a pasted line, lines joined, what a formatter made): nothing is written, your text stays in the editor, and the message says to break the line.
  - For developers: `editor.open` answers `readOnly: true` with `readOnlyReason: "long-line"`, `editor.save` refuses with the code `long-line`, and `editor.changes` answers `reload` when the text of the base or of the disk has such a line. `editor.read` now names in `cut` a first line after a BOM whose cut fell inside a character.
- **Editing a file of very many short lines** (20 MB of empty lines, say) with the agent’s `edit` by `lines`, or with `editor.applyEdits`, no longer runs the plugin out of memory: the lines are walked, not listed.
- An instruction text a reply was sent keeps a document of its own in the editor, whatever the workspace’s files are named: opening it can no longer show, nor leaving it drop, the unsaved edits of a file named `sent:<fingerprint>`. Opened again from another reply or under another file’s name, its header and its tab say the new name and day, the editor and its cursor staying.
- The open file’s wand (**Explain this file**) now stands in the file’s header, after Copy path, Save and the Text | Rendered switch, rather than alone on an empty band between the header and the file. A right-click on the header opens the same menu as before, and with no file open there is no wand.

## [0.15.4] - 2026-12-18

### Added

- The agent's `edit` and `write` record which conversation wrote each uncommitted line range, in `.git/papote-line-owners.json`, so **Ask about these lines** (the Files editor's and the Git diff's right-click menu) can open the conversation that wrote a selection.

### Changed

- Rebuilt for Papote 0.1.17.

## [0.15.3] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.15.2] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.15.1] - 2026-12-16

### Changed

- The agent's `search` tool says when a query that looks like a regular expression (`a|b`, `.*`, `\b`, `\d`, `^` first, `$` last…) found nothing because it was searched as plain text: its `note` adds that `regex: true` searches it as a pattern. What is searched does not change, and the Files tab's search is unchanged. The descriptions of `query` and `regex` say that `|` and the other operators are literal without `regex: true`.
- Rebuilt for Papote 0.1.14.

## [0.15.0] - 2026-12-14

### Added

- **The Files tab follows the worktree you view.** When you pick a conversation's worktree in the Git branch chip, the Files tab shows `.papote/work/<slug>` instead of the main checkout: the tree, quick open, search, the editor, saves, rename, copy and delete all act there, and a banner above the tree names the worktree with **Back to the main checkout**. Viewing a worktree changes only what you see: no conversation moves.
  - Each root keeps its own editor tabs and unsaved buffers; switching back brings them back as they were. The file you had open stays open when the other root has it.
  - A worktree that was ended or deleted brings you back to the main checkout, with a toast; its files with unsaved edits stay in memory, never opened in the main checkout.
  - For developers: every view handler takes an optional `folder` (the worktree's slug), and the editor's handlers are reached as `wt.<slug, - written _>.editor.*`; an unknown or unsafe slug answers an error starting with `worktree-gone`.

### Changed

- The agent's tools work in the conversation's working folder when it is a worktree inside the workspace folder, and refuse a working folder outside it. Notices about a file of another root carry its `folder`, and the Files tab acts on them only while it shows that root.

## [0.14.2] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.14.1] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.14.0] - 2026-12-12

### Added

- Image previews in the Files tab; no new permission.
  - **Images open as a preview:** a PNG, JPEG, GIF or WebP file up to 2.5 MB is shown on a checkerboard, fitted to the pane, with a line of facts (“PNG image · 1,440 × 900 · 172 kB”). A change on disk shows the new image. A larger image keeps the binary file’s sentence and says why it is not previewed.
  - **SVG: Code | Preview.** An SVG still opens in the editor; the switch in the file’s header shows it drawn. It is drawn as an image, so its scripts never run. Unsaved edits are not in the preview, and it says so.
  - The type is read from the file’s first bytes, never from its name. The agent’s `read` is unchanged: it never gives an image’s bytes.
  - For developers: the handler `file.image { path }` answers `{ path, mime, data, size, version, width?, height? }` for `ui-image`; `file.info` adds `image`, `mime` and `version` for an image.

## [0.13.6] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.13.5] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.13.4] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.13.3] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.13.2] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7.

## [0.13.1] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.13.0] - 2026-12-08

### Added

- Two new places other plugins can fill, and Copy and Paste in the Explorer; no new permission.
  - **Colours and a status letter on the Explorer’s rows:** a plugin can mark files in the tree (the Git plugin shows modified, added, deleted, untracked and conflicted files).
  - **Change bars in the editor’s gutter:** a plugin can mark added, modified and removed lines, live as you type (the Git plugin draws them against HEAD).
  - **Copy, Paste, Copy name and Copy path** in the Explorer’s row menu: Copy (Ctrl C) and Paste (Ctrl V) put a copy of a file or folder in another folder, or beside it as “name copy”; Copy name and Copy path put the name or the full path on the clipboard.
  - **For other plugins:** the slots `files.tree.decorations` and `files.editor.changes`; their answers are data, checked before they are drawn.

### Fixed

- The agent’s edit and write never go through a symbolic link (a link to `.git` could have carried a write into Git’s folder); a script stays executable after a save; a search without `rg` stops in time on a large folder instead of restarting the plugin; a file of one very long line no longer breaks a read; Ctrl K opens files whose name holds `#` or `%`.

## [0.12.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

## [0.12.1] - 2026-12-05

### Changed

- Rebuilt with the current plugin SDK; no change in behaviour.

## [0.12.0]

### Added

- Delete to the system trash, with Undo, in the Files tab and for the agent; no new permission.
  - **Right-click a row and choose Delete**, or select it and press **Delete**: the file or folder (a folder goes whole) moves to the system trash. Its open tabs close first; one with unsaved edits asks, as closing a tab does, and Cancel deletes nothing.
  - **Undo** in the toast puts it back, for 10 minutes, on every OS: Papote keeps its own copy of items up to 256 MB. A larger item still goes to the trash, without Undo here. Nothing is put back over a file made at the same place since.
  - **Never deleted for good:** on a drive with no trash (a network share), nothing is deleted and the toast says so.
  - **The agent’s delete goes to the trash too**, after you confirm as before: the Files tab closes the file’s tab and offers **Undo** in the same toast.

## [0.11.0]

### Added

- A prepared conversation on the whole open file, and no new permission.
  - **Right-click the open file’s header**, or press the wand at its end, for **Explain this file**: a new conversation opens with a prompt naming the file, unsent, for you to edit and send.
  - **For other plugins:** the open file’s header is a new menu place, `files.editor`, with the facts `path` and `link`; a plugin may ship its own prepared conversations there.

## [0.10.0]

### Added

- Two prepared conversations on a selection of code, and no new permission.
  - **Select lines in the editor**, then right-click (or press the wand under the selection) for **Explain these lines** or **Write tests for this**: a new conversation opens with a prompt naming the file and the lines and holding the selected text, unsent, for you to edit and send.
  - **For other plugins:** the editor selection is a new menu place, `files.editor-selection`, with the facts `path`, `from`, `to`, `lines`, `link` and `selection`; a plugin may ship its own prepared conversations there.

## [0.9.0]

### Added

- Two settings for the editor, and no new permission.
  - **When a file changes on disk** (`onDiskChange`): *Merge what doesn’t overlap, with Undo; ask on a clash* stays the default. *Always ask* never merges: every change on disk to a file with unsaved edits shows the strip with **Compare**, **Keep mine** and **Take theirs**, and so does a save that finds the file changed. A file without unsaved edits still reloads silently.
  - **Auto save** (`autoSave`): *Off* (the default), *After a delay* (`autoSaveDelayMs`, 1000 ms after you stop typing) or *When the editor loses focus*. An auto save is the same as Ctrl S: the save chain runs, and a file changed on disk is not overwritten. It shows no “Saved” toast, and never runs while a clash with the disk waits for you.

## [0.8.3]

### Changed

- The agent’s `write` now asks you first.
  - **Confirmation:** every call of the `write` tool, creating a file as well as replacing one, raises a confirmation card ("Files: write") showing the arguments. `edit`, `read` and `search` are not asked. No new permission.

## [0.8.2]

### Changed

- Small fix, no new permission.
  - **Tools:** the agent’s `search` tool no longer says the matches per file default to 50: it says the default is the *Max matches of a one-file search* setting.
  - **Extension points:** the Files tab’s own menus, the row menu (`files.tree-row`) and the editor tab menu (`files.editor-tab`), are now declared in `offer`, with the context fields they pass.

## [0.8.1]

### Fixed

- Fixes, and no new permission.
  - **Rename:** renaming a file to the same name in another letter case no longer replaces another file of that spelling on a disk that tells them apart.
  - **Safe writes:** a save, an agent’s edit or write, goes through a temporary file renamed over the file, so a write cut off part-way leaves the old file or the new one, never half of it.
  - **Search:** a search in a folder honours that folder’s own `.gitignore`; excluded files are matched from the workspace folder, whatever folder is searched; a pattern such as `*.rs` finds files at any depth, with `rg` or without. What a search skipped is told in one shape.
  - **Search in one file:** a match shown as context is no longer counted among those not shown.
  - **Time:** `rg` is stopped in time for the Files tab’s searches to answer; a search that takes too long says so, rather than searching again more slowly.
  - **Edits:** an edit by lines can add the file’s last line break, and an edit by text keeps a CRLF file CRLF.
  - **Large files:** reading a few lines of a large file no longer reads all of it each time.
  - **The tab:** switching between Explorer and Search keeps the keyboard on the tabs.

## [0.8.0]

### Added

- Other plugins can now add to the editor, through Papote: marks in the gutter before the line numbers, underlined problems with a note at the line’s end, a line of actions above a line, a card on hover and go to definition (F12 or Ctrl click; several places open a short list). Each is asked about the saved file when it opens and after each save, and a plugin that asks for it also gets the text as you type, a short pause after you stop (Delay before the buffer goes to plugins, 300 ms; nothing is sent past Largest buffer sent to plugins, 1024 KB). A save now runs the save chain: plugins that change the text on save run one after the other, the result is written and shown in the editor; one that fails stops the save, nothing is written and the tab says why (Format on save turns it off). A plugin that cannot answer is noted once, quietly. No new permission.

## [0.7.0]

### Added

- Changes on disk come into the file you are editing. Files looks at the open file every two seconds (and at once when the agent writes it): with no unsaved edits the editor simply shows the new text; with unsaved edits, the changes that don’t touch your lines are merged into them, and a strip says so with Undo the merge and Compare, beside a toast. A change on a line you edited is not merged: a strip offers Compare, Keep mine (your next save writes over the disk) and Take theirs (undoable in the editor). The same happens when you save over a file that changed: what can merge is merged and saved, a clash asks. Compare shows the disk against your version side by side (one column when narrow), with Use On disk and Use Yours for each change; it closes when none is left. The agent no longer writes over unsaved edits: its edit or write of a file you have unsaved edits in is shown in the editor as a proposal to accept or reject, and the agent is told it is pending; one that no longer fits your lines says it is out of date, with Compare. Reload from disk is gone: Take theirs does it, and can be undone. Files keeps the text of recent versions in its own data folder to say what changed. No new permission.

## [0.6.0]

### Added

- A file over the editor’s limit (Largest file the editor opens) now opens in the editor, read-only, a part at a time, with a scroll bar for the whole file; before, the tab said it was too large. Ctrl F in such a file searches all of it on disk: matches come in as Files scans, the count says "so far" until the scan ends, and next and previous go to the part that holds the match. Its regular expressions are read as in the editor’s own find, except look-ahead, look-behind and back-references, which a search on disk cannot do. Moving through a large file is faster: Files keeps each file’s version and where its lines start until the file changes, instead of reading all of it for every part. No new permission.

## [0.5.3]

### Changed

- A tab comes back exactly where you left it, to the pixel: the line at the top stays at the top, and your selection comes back even when it was off screen, without moving the view or taking the focus. A rendered Markdown file now comes back to its place too, kept apart from its place in Text; when the file changed meanwhile, it comes back to the heading you were under. A link, a search result or Go to file at a line still goes to that line. No new permission.

## [0.5.2]

### Changed

- A tab without unsaved edits comes back where you left it: the lines you were looking at and your selection, instead of the top of the file. It still shows the file as on disk, so a change made meanwhile is there; when the file got shorter, it stops at its end. A link, a search result or Go to file at a line still goes to that line. The selection comes back only when it was on screen, and coming back puts the focus in the text. A rendered Markdown file still starts at the top. No new permission.

## [0.5.1]

### Changed

- In the Explorer, the arrow keys, Home, End, Page Up, Page Down and typing a name only move the selection; they no longer open the file they stop on. A file opens on a click, on Enter or on a double-click (one tab). A click on a folder still opens or closes it. No new permission.

## [0.5.0]

### Added

- Editor tabs. Each file you open (from the Explorer, Go to file, a search result, a file: link or a link in a Markdown file) opens in a tab of its own above the file, after the current one; opening a file that has a tab goes to that tab. A tab shows the file's icon and name (with its folder when two open files share a name), a dot while it has unsaved edits and a lock when it is read-only. Closing a tab with unsaved edits asks Save, Don't save or Cancel. Ctrl W closes the current tab, Ctrl Tab and Ctrl Shift Tab go to the next and previous, a middle click closes one, and tabs can be dragged. Right-click a tab for Close, Close the others, Close to the right, Save and Reveal in the Explorer. Unsaved edits keep their place in the file across a switch of tab. Open tabs last until the plugin reloads. No new permission.

## [0.4.3]

### Changed

- Save moves to the right end of the file’s row, just before the Text | Rendered switch; the file’s name stays alone on the left. No new permission.

## [0.4.2]

### Changed

- The Explorer and Search tabs run flush to the top and sides of the left side, with no margin around them, and the New file and New folder buttons and the search field sit just under them. No new permission.

## [0.4.1]

### Changed

- The Files tab now runs edge to edge: the file’s name and Save, the Explorer and Search tabs, the New file and New folder buttons, the search field and its options, and the tab’s messages keep a small margin from the edges and the divider, while the tree, the editor and a rendered Markdown file use the whole width. The Text | Rendered switch sits at the right end of the file’s row. No new permission.

## [0.4.0]

### Added

- A Markdown file (.md, .markdown) opens Rendered, with a Text | Rendered switch beside Save; going back to a file keeps the way you last showed it. Rendered shows the file as last saved: with unsaved edits it says so, and the edits stay in Text. Links in a rendered file open the file they name in Files, show a folder in the Explorer, or say in a message that the file cannot be opened; web links open in your browser. A file: link, a line or a search in a Markdown file opens it as Text. No new permission.

## [0.3.4]

### Changed

- A click on a folder in the Explorer opens it, and a second click closes it, as the arrow beside it does; the arrow keys, a right-click and a Ctrl or Shift click only select it. In Go to file (Ctrl P), Enter pressed right after typing opens the file matching what you typed (the one it names when it is a path, `main.rs:12` at its line), waiting for the results; it no longer opens the first file of the earlier list, and with no match the dialog stays open. No new permission.

## [0.3.3]

### Fixed

- Opening another file after one Files could not show (a binary file, or one over the size limit, found by the editor) no longer stops the tab with Reload; the document that could not be shown is closed. No new permission.

## [0.3.2]

### Fixed

- Going back to the Explorer after Search shows the tree again, with the folders you had opened and the file you had selected; Search keeps its query, options and results across the switch. The console no longer shows "Papote refused a change: bad-node" when the tab starts, and the New file and New folder buttons follow Papote's language. No new permission.

## [0.3.1]

### Added

- Ctrl P, Ctrl Shift F, New file and New folder work from any tab: they open the Files tab, keeping the file it had open. In Ctrl K, Files’ rows follow the language Papote gives (English only for now, other languages fall back to it). Images and JSON files have their own icons, and Save its icon. No new permission: Files keeps its grant.
