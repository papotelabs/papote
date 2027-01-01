// A parameter of the address that holds a web address (`/w/<ws>/browser?open=<url>`, a link the
// person clicked, maybe from a secret conversation's message, its query maybe holding a token):
// shown in the address while its view takes it, never written to storage (state/tabPlaces.ts,
// placeMemory.ts). Pure.

/** A scheme, then `//`: `https://…`, `http://…`, `ftp://…`. */
const WEB_ADDRESS = /^[A-Za-z][A-Za-z0-9+.-]*:\/\//;

/** Whether `value` reads as a web address. */
export function isWebAddress(value: string): boolean {
  return WEB_ADDRESS.test(value.trim());
}

/** `address` (an in-app path, query and fragment) without its parameters that hold a web address. */
export function withoutWebAddresses(address: string): string {
  const url = new URL(address, "https://papote.invalid");
  const params = new URLSearchParams(url.search);
  const held = [...params].filter(([, value]) => isWebAddress(value)).map(([key]) => key);
  if (held.length === 0) return address;
  for (const key of held) params.delete(key);
  const search = params.toString();
  return `${url.pathname}${search === "" ? "" : `?${search.replaceAll("+", "%20")}`}${url.hash}`;
}
