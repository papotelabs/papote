// What a person does to a settings field that saves at once, for the drawn tests: types (an
// `input` event), leaves it (`blur`), presses a key on it; and a promise settled from outside.

export function typeIn(el: HTMLInputElement, text: string): void {
  el.value = text;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

export function leave(el: HTMLElement): void {
  el.dispatchEvent(new FocusEvent("blur"));
  el.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
}

export function press(el: HTMLElement, key: string): void {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
}

/** A promise and the functions that settle it. */
export function deferred<T = void>() {
  let resolve: (value: T) => void = () => undefined;
  let reject: (error: unknown) => void = () => undefined;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
