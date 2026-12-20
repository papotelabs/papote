// A sent message's files that are not images, drawn after its images and before its text in the
// order of its blocks: a chip each, with its icon, name and size; its place in the working folder
// on hover.

import type { Block } from "@bindings/Block";
import { For } from "solid-js";
import { CATALOGUE_LOCALE } from "../../state/catalog";
import { fwt } from "../../state/fileStrings";
import { formatBytes } from "../../state/usage";
import { Glyph } from "../lib";
import * as F from "./fileLook";

export type FileBlock = Extract<Block, { type: "file" }>;

/** The file blocks of a message, in order. */
export function fileBlocks(blocks: readonly Block[]): FileBlock[] {
  return blocks.filter((b): b is FileBlock => b.type === "file");
}

export function MessageFiles(props: { blocks: readonly Block[] }) {
  return (
    <ul class={F.MSG_FILES} aria-label={fwt("sentList")} data-message-files>
      <For each={fileBlocks(props.blocks)}>
        {(block) => (
          <li class={F.MSG_CHIP} title={block.path} data-file={block.attachment}>
            <Glyph name="file" class={F.ICON} />
            <span class={F.NAME}>{block.name}</span>
            <span class={F.MSG_SIZE}>{formatBytes(block.size, CATALOGUE_LOCALE)}</span>
          </li>
        )}
      </For>
    </ul>
  );
}
