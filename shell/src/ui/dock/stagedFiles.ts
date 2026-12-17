// The New conversation form's files that are not images: held in the page until Start created the
// conversation to upload them into (draftFiles.ts then sends them, as the composer's). A file over
// the limit, or any file outside a workspace (it is placed in the conversation's folder), is
// refused as it comes, with the words that say why.

import { createSignal, untrack } from "solid-js";
import { fileName, tooBigNotice, FILE_LIMITS, type DraftFile, type FileAdmit } from "../../state/draftFiles";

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
    setNotice(tooBigNotice(blobs));
    const taken = blobs.filter((b) => b.size <= FILE_LIMITS.bytes).map((blob) => ({ key: `new-file-${String(++nextStaged)}`, blob }));
    setList((l) => [...l, ...taken]);
  };
  const remove = (key: string) => {
    setList((l) => l.filter((s) => s.key !== key));
  };
  /** As the composer's chips draw them: waiting, not uploading yet. */
  const shown = (): DraftFile[] =>
    list().map((s) => ({ key: s.key, state: "ready", name: fileName(s.blob), size: s.blob.size, received: 0, attachment: null, path: null, error: null }));
  /** What Start uploads, read once. */
  const blobs = (): Blob[] => untrack(() => list().map((s) => s.blob));
  /** Why the files cannot go where the form starts now (the In select may have changed since they were added). */
  const refused = (): string | null => {
    if (list().length === 0) return null;
    const a = admit();
    return a.ok ? null : a.reason;
  };
  return { list, notice, refused, add, remove, shown, blobs };
}
