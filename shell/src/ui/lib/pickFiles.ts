// The system's file picker, for a control that takes files from the person's computer (the
// composer's Attach). An `<input type="file">` made here and never put on the page, so no raw
// input is drawn; it resolves with the files chosen, none when the picker is closed. The person's
// choice in the system's dialog counts as their press where the opening one landed
// (api/trustedInput.ts), however long the dialog stayed open.

import { pickerOpened } from "../../api/trustedInput";

export function pickFiles(options: { accept: string; multiple: boolean }): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = options.accept;
    input.multiple = options.multiple;
    const answered = pickerOpened();
    input.addEventListener("change", (e) => { answered(e); resolve(Array.from(input.files ?? [])); }, { once: true });
    input.addEventListener("cancel", () => { resolve([]); }, { once: true });
    input.click();
  });
}
