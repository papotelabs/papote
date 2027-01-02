// jsdom has no `isContentEditable`: the browser's, read from the nearest `contenteditable`, for the
// tests that ask whether a key pressed in CodeMirror's content is typing (keys/typing.ts).

export function stubContentEditable(): void {
  if (Object.getOwnPropertyDescriptor(HTMLElement.prototype, "isContentEditable")) return;
  Object.defineProperty(HTMLElement.prototype, "isContentEditable", {
    configurable: true,
    get(this: HTMLElement): boolean {
      const value = this.closest("[contenteditable]")?.getAttribute("contenteditable");
      return value === "" || value === "true" || value === "plaintext-only";
    },
  });
}
