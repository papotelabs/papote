// A folder was picked to install a plugin from: "Use this folder how?" (wiki: Installing from a
// folder or a zip, "A folder: ask each time"; mockup marketplace-install-file's #fc). Install a
// copy plans with `mode: "copy"`. "Use this folder while I develop it" adds the folder as a saved
// Local folder source (`plugin.sourceAdd`, state/folderDevelop.ts). A zip never asks.
//
// The two answers are a radio group and Continue, the library's own controls, where the mockup
// draws two large buttons that act at once.

import { createSignal } from "solid-js";
import { Button, Dialog, RadioGroup, type FullChoice } from "../lib";
import { IF_PATH } from "./installLook";
import { ins } from "./installStrings";

const CHOICES: FullChoice[] = [
  {
    value: "copy",
    label: ins("folder.copy"),
    icon: "package",
    detail: ins("folder.copy.detail"),
  },
  {
    value: "develop",
    label: ins("folder.develop"),
    icon: "wrench",
    detail: ins("folder.develop.detail"),
  },
];

export function FolderChoiceDialog(props: { path: string; onCopy: () => void; onDevelop: () => void; onClose: () => void }) {
  const [choice, setChoice] = createSignal<string>("copy");
  return (
    <Dialog open title={ins("folder.title")} class="text-start" aria-describedby="fc-d" data-dialog="install-folder-choice" onClose={() => { props.onClose(); }}>
      <p id="fc-d" class="m-0 text-sm">
        <span class={IF_PATH}>{props.path}</span>
      </p>
      <RadioGroup label={ins("folder.title")} value={choice()} options={CHOICES} data-choice="install-folder" onChange={setChoice} />
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" onPress={() => { props.onClose(); }}>{ins("cancel")}</Button>
        <Button size="large" tone="primary" autofocus data-action="folder-choice-continue" onPress={() => { if (choice() === "develop") props.onDevelop(); else props.onCopy(); }}>{ins("folder.continue")}</Button>
      </div>
    </Dialog>
  );
}
