// The system's file picker, for a control that takes files from the person's computer (the
// composer's Attach). An `<input type="file">` made here and never put on the page, so no raw
// input is drawn; it resolves with the files chosen, none when the picker is closed.

export function pickFiles(options: { accept: string; multiple: boolean }): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = options.accept;
    input.multiple = options.multiple;
    input.addEventListener("change", () => { resolve(Array.from(input.files ?? [])); }, { once: true });
    input.addEventListener("cancel", () => { resolve([]); }, { once: true });
    input.click();
  });
}
