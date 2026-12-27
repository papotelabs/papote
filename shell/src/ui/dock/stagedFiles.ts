// The New conversation form's files that are not images: held in the page until Start created the
// conversation to upload them into (draftFiles.ts then sends them, as the composer's). A file over
// the limit, or any file outside a workspace (it is placed in the conversation's folder), is
// refused as it comes, with the words that say why.

import { createSignal, untrack, type Accessor } from "solid-js";
import { fileName, fitFiles, type DraftFile, type FileAdmit } from "../../state/draftFiles";

interface Staged {
  key: string;
  blob: Blob;
}

let nextStaged = 0;

export function createStagedFiles(admit: () => FileAdmit) {
  const [list, setList] = createSignal<Staged[]>([]);
  const [notice, setNotice] = createSignal<string | null>(null);
  const add = (blobs: readonly Blob[]) => {
    if (blobs.length === 0) return;
    const a = admit();
    if (!a.ok) {
      setNotice(a.reason);
      return;
    }
    const fit = fitFiles(blobs, list().length);
    setNotice(fit.notice);
    const taken = fit.taken.map((blob) => ({ key: `new-file-${String(++nextStaged)}`, blob }));
    setList((l) => [...l, ...taken]);
  };
  const remove = (key: string) => {
    setList((l) => l.filter((s) => s.key !== key));
  };
  /** As the composer's chips draw them: waiting, not uploading yet. */
  const shown = (): DraftFile[] =>
    list().map((s) => ({ key: s.key, state: "ready", name: fileName(s.blob), size: s.blob.size, received: 0, attachment: null, path: null, error: null }));
  return { list, notice, add, remove, shown, ...stagedReads(() => list(), admit) };
}

/**
 * What Start reads of the form's staged images or files: `blobs`, what it uploads, read once; and
 * `refused`, why they cannot go where the form starts now (the agent or the In select may have
 * changed since they were added), null when they can or there are none.
 */
export function stagedReads(list: Accessor<readonly { blob: Blob }[]>, admit: () => FileAdmit) {
  const blobs = (): Blob[] => untrack(() => list().map((s) => s.blob));
  const refused = (): string | null => {
    if (list().length === 0) return null;
    const a = admit();
    return a.ok ? null : a.reason;
  };
  return { blobs, refused };
}
