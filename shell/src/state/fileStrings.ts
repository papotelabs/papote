// The words of files attached to a message (any type beside images): the composer's and the New
// conversation form's chips, their refusals, and a sent message's chips. English catalogue in the
// pattern of conversationStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  /** The paperclip's tooltip: it takes images and any other file. */
  "attach.title": "Attach files or images",
  /** Over the box while files are dragged over it. */
  "drop.hint": "Drop files to attach them",
  /** The Send button's tooltip while a file or an image is still uploading. */
  "send.waiting": "Wait until the attachments are uploaded",
  /** The draft's strip of file chips. */
  "list": "Attached files",
  /** A sent message's file chips. */
  "sentList": "Files",
  /** Refused before uploading: over the server's limit of 52428800 bytes. */
  "tooBig": "{name} is over 50 MB, the most a file can be",
  "tooBigMany": "{count} files are over 50 MB, the most a file can be",
  /** Refused: a message takes at most 20 files. */
  "tooMany": "A message takes at most {count} files; the others were not attached",
  /** Refused outside any workspace: the file is placed in the conversation's working folder. */
  "noWorkspace": "Files can be attached only in a workspace, where the agent reads them",
  /** A file's upload stopped short: the server took no more of its bytes. */
  "stalled": "The upload stopped before the end",
  /** The chip's progress bar, for a screen reader. */
  "uploading": "Uploading {name}",
  "remove": "Remove {name}",
  /** A failed chip, for a screen reader and on hover. */
  "failed": "{name}: {error}",
} as const;

export type FileStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const fwt = catalogue(EN).t;
