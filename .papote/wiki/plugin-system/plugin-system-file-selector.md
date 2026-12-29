# Plugin system › File selector

A view cannot read the disk, so it cannot show a file picker of its own. The shell has one, and a view asks for it with `ui-path-field` or `ui-file-dialog`; the listing never reaches the worker, only the chosen path does. This page is for a developer who lets a person pick a path in a view or a setting. Part of [[Plugin system]].

## The two components

| Component | What it is | Props | Event |
|---|---|---|---|
| `ui-path-field` | A path in a text field with **Browse…** after it. The shell owns the value; a typed path is checked (it exists, is of `mode`, is writable when asked) before `change` | `label` (required), `mode`, `value`, `placeholder`, `disabled`, `extensions`, `writable`, `start` | `change { path }` |
| `ui-file-dialog` | The dialog alone, modal like `ui-dialog`; the view owns `open` | `open`, `title` (required), `confirm` (the choosing button's label), and `mode`, `value`, `extensions`, `writable`, `start` | `change { path }`, `close` |

`mode` is `file`, `folder` or `any`. `extensions` are lowercase without the dot and apply to files; others are dimmed. `writable` asks for a place the plugin may write. `value` is where the dialog opens, `start` the folder it opens at when `value` is empty or unreadable (in the shell's own components, a list of folders: the first that lists). The types are `PathPicking` in [choices.ts](file:packages/plugin/src/choices.ts); the Terminal plugin's profile form is a short example ([profiles.ts](file:plugins/terminal/views/profiles.ts)).

The dialog ([FileDialog.tsx](file:shell/src/ui/lib/FileDialog.tsx)) shows one folder at a time: a path field, Up, breadcrumbs, a virtual list with folders first, and a footer on one line: a **Show hidden folders** checkbox in `folder` mode (**Show hidden files** otherwise), what the folder holds (its folders alone in `folder` mode; no zero count, none at the top) or why Choose is off, then Cancel and Choose. A folder that cannot be read shows why in the list's place ("There is no folder at this path." for a missing one). The shell uses the same two parts for its own pickers (Settings › This workspace › Folder, a new workspace, a plugin install), listing the whole machine. The New workspace picker opens at the folder last chosen there (`localStorage` key `papote.picker.folder`), else the home folder, else the top ([fs.ts](file:shell/src/state/fs.ts)); a plugin's scoped picker never gets these. Opened before the settings that say where the home folder is are read, it waits in its loading state, then opens there. A `value` that is a file opens its folder with the file highlighted; a start that is gone or has become a file is passed over for the next ([fileDialogOpen.ts](file:shell/src/ui/lib/fileDialogOpen.ts)).

## What a plugin may list

The bridge ([RemotePath.tsx](file:shell/src/ui/plugins/RemotePath.tsx)) lists through `fs.list` and `fs.stat`, giving the server the workspace and plugin from the view's own context, never from a prop, so a view cannot name another plugin's folders.

| Rule | In the code |
|---|---|
| Roots | The plugin's `files.read` and `files.write` folders, resolved as the runner's pre-opens are; its `${data}` and cache folders are left out ([granted_roots.rs](file:crates/papote-core/src/plugin/granted_roots.rs)). The top of the list is those roots |
| Refused before any read | A path over 4,096 bytes, with a NUL, or starting with two separators (a network path) |
| Links | Never entered in a plugin's use, listed as `other`; the shell's own use follows them |
| Size | At most 2,000 entries, folders first; `more` counts the rest |
| Access | Each answer says what the plugin may do there (`write` or not) |

A refusal is the error `-32007` with `data.reason` one of `denied`, `not-found`, `not-a-folder`, `outside-grant` (the same answer whether the path exists or not), `no-roots` or `unreadable` ([fs_rpc.rs](file:crates/papote-server/src/fs_rpc.rs), [fs_methods.rs](file:crates/papote-server/src/fs_methods.rs)). Grants are in [[Plugin grants]].

## In a plugin's settings

A setting with `"format": "path"`, on a string or a list of strings, is drawn with the same picker. `pathMode` (`file`, `folder`, default `any`) is the dialog's `mode`; `pathExtensions` (at most 20, each up to 16 characters) needs `"pathMode": "file"`. The value is relative to the workspace folder, `/`-separated, without `..`, and the check is lexical ([path_format.rs](file:crates/papote-core/src/plugin/settings/path_format.rs)). A folder outside the workspace is a different case, `"pathScope": "absolute"`, which needs `"pathMode": "folder"` ([folder.rs](file:crates/papote-core/src/plugin/settings/folder.rs)).
