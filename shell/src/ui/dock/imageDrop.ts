// Files dropped on a form or pasted into its text box (the composer and the New conversation
// form; wiki: Conversations and agents, "Images in messages"): the drop highlight while files are
// dragged over it, and what a drop or a paste brings handed on as blobs, images and other files
// alike (state/attachSort.ts sorts them).

import { createSignal, type Accessor } from "solid-js";
import { pastedAttachments } from "../../state/attachSort";
import { dragHasFiles } from "../../state/images";

export interface ImageDrop {
  /** Whether files are dragged over the form: it draws its drop highlight. */
  dragging: Accessor<boolean>;
  onDragEnter: (e: DragEvent) => void;
  onDragOver: (e: DragEvent) => void;
  onDragLeave: (e: DragEvent) => void;
  onDrop: (e: DragEvent) => void;
  /** For the text box: a paste holding files attaches them instead of pasting text. */
  onPaste: (e: ClipboardEvent) => void;
}

const hasFiles = (e: DragEvent) => dragHasFiles(Array.from(e.dataTransfer?.types ?? []));

/** `dropped` gets the files of a drop, `pasted` the files of a paste (pastedAttachments). */
export function createImageDrop(dropped: (files: Blob[]) => void, pasted: (files: Blob[]) => void): ImageDrop {
  const [dragging, setDragging] = createSignal(false);
  // dragenter and dragleave fire for each child crossed: a count says when the drag left the form.
  let depth = 0;
  const step = (e: DragEvent, by: 1 | -1 | 0) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = Math.max(0, depth + by);
    setDragging(depth > 0);
  };
  return {
    dragging,
    onDragEnter: (e) => { step(e, 1); },
    onDragOver: (e) => { step(e, 0); },
    onDragLeave: (e) => { step(e, -1); },
    onDrop: (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      depth = 0;
      setDragging(false);
      dropped(Array.from(e.dataTransfer?.files ?? []));
    },
    onPaste: (e) => {
      if (!e.clipboardData) return;
      const files = pastedAttachments(e.clipboardData);
      if (files.length === 0) return;
      e.preventDefault();
      pasted(files);
    },
  };
}
