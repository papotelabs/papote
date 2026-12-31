// The words of the two inputs that name something of the workspace, `file` and `conversation`
// (wiki: Prepared conversations › A preset), shared by the Start dialog and the editor. English
// catalogue in the pattern of catalog.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "file.control": "The path holds a line break or another control character: give a path relative to the workspace folder.",
  "file.unc": "This is a network (UNC) path: give a path relative to the workspace folder.",
  "file.absolute": "This is an absolute path: give a path relative to the workspace folder.",
  "file.drive": "This path names a drive: give a path relative to the workspace folder.",
  "file.parent": "A \"..\" segment leaves the workspace folder: give a path inside it.",
  "file.outside": "This file is outside the workspace folder: pick one inside it.",
  "file.placeholder": "docs/spec.md",
  "file.hint": "A path relative to the workspace folder. The message gets the path, never the file's contents.",
  "file.noFolder": "This workspace has no folder, so there is nothing to browse: type a path relative to the folder it will have, or set the folder in Settings › This workspace.",
  "file.loading": "Reading the workspace folder…",
  "file.failed": "The workspace folder could not be read: {message} Typing a path still works.",
  "conversation.placeholder": "Search by title…",
  "conversation.hint": "The message gets its title and id, never its messages.",
  "conversation.loading": "Loading this workspace's conversations…",
  "conversation.none": "This workspace has no conversation yet.",
  "conversation.noMatch": "No conversation's title holds “{query}”.",
  "conversation.failed": "The conversations could not be read: {message}",
  "conversation.clear": "Clear {label}",
  "retry": "Retry",
} as const;

export type RefStringKey = keyof typeof EN;

export const prf = catalogue<RefStringKey>(EN);
