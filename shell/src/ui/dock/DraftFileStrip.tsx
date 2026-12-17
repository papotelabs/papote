// The draft's files that are not images, as chips in the composer's box (and the New conversation
// form) beside the image thumbnails: each with its icon, the name the server kept, its size, a
// progress line while it uploads, its reason when it failed, and a ✕ ("Remove report.pdf").

import { For, Show } from "solid-js";
import { progressOf, type DraftFile } from "../../state/draftFiles";
import { fwt } from "../../state/fileStrings";
import { CATALOGUE_LOCALE } from "../../state/catalog";
import { formatBytes } from "../../state/usage";
import { Glyph, IconButton } from "../lib";
import { cx } from "../lib/native";
import * as F from "./fileLook";

export function DraftFileStrip(props: {
  files: readonly DraftFile[];
  onRemove: (key: string) => void;
  /** Puts the focus in the message box, once the last file is gone; default: the composer's. */
  focusBox?: () => void;
}) {
  let list: HTMLUListElement | undefined;
  // Focus goes on to the ✕ now in its place, or the one before, else back to the message box.
  const remove = (key: string, index: number) => {
    props.onRemove(key);
    requestAnimationFrame(() => {
      const buttons = list?.isConnected ? Array.from(list.querySelectorAll<HTMLElement>("[data-action=remove-file]")) : [];
      const next = buttons[Math.min(index, buttons.length - 1)];
      if (next) next.focus();
      else if (props.focusBox) props.focusBox();
      else document.getElementById("composer-input")?.focus();
    });
  };
  return (
    <ul ref={list} class={F.STRIP} aria-label={fwt("list")} data-draft-files>
      <For each={props.files}>
        {(file, i) => {
          const percent = () => Math.round(progressOf(file) * 100);
          return (
            <li
              class={cx(F.CHIP, file.state === "failed" && F.CHIP_FAILED)}
              title={file.state === "failed" ? fwt("failed", { name: file.name, error: file.error ?? "" }) : (file.path ?? file.name)}
              data-draft-file={file.key}
              data-state={file.state}
            >
              <Glyph name="file" class={F.ICON} />
              <span class={F.NAME}>{file.name}</span>
              <span class={F.SIZE}>{formatBytes(file.size, CATALOGUE_LOCALE)}</span>
              <Show when={file.state === "failed" && file.error}>{(error) => <span class={F.ERROR} role="alert">{error()}</span>}</Show>
              <Show when={file.state === "uploading"}>
                <span
                  class={F.BAR}
                  style={{ "inline-size": `${String(percent())}%` }}
                  role="progressbar"
                  aria-label={fwt("uploading", { name: file.name })}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={percent()}
                  data-uploading
                />
              </Show>
              <IconButton
                class={F.REMOVE}
                icon="x"
                size="small"
                label={fwt("remove", { name: file.name })}
                data-action="remove-file"
                onPress={() => { remove(file.key, i()); }}
              />
            </li>
          );
        }}
      </For>
    </ul>
  );
}
