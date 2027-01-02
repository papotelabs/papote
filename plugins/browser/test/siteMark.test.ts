// The address bar's site mark for a page that did not load: never "Secure" (the lock), whatever the
// scheme; a certificate the page failed shows a warning mark of its own.

import { describe, expect, it, vi } from "vitest";
import { siteKind, siteMark } from "../views/chromeModel.ts";
import { words } from "../views/strings.ts";
import { backend, field, lifecycle, person, send, settled, shell, start, strip, type World } from "./harness.ts";

lifecycle();

const w = words("en");
const world = (over: Partial<World> = {}): World => ({ tabs: [person(1)], active: "t1", ...over });
const badges = () => shell.all("ui-badge").map((b) => ({ text: shell.text(b), tone: b.props.tone, icon: b.props.icon }));

describe("siteKind", () => {
  it("is the scheme's mark for a page that loaded", () => {
    expect(siteKind("https://docs.rs/", null)).toBe("secure");
    expect(siteKind("http://example.org/", null)).toBe("insecure");
    expect(siteKind("http://localhost:5173/", null)).toBe("local");
  });

  it("is a certificate warning for a page that failed its certificate, and nothing for any other failed load", () => {
    expect(siteKind("https://expired.badssl.com/", { code: "net::ERR_CERT_DATE_INVALID" })).toBe("certificate");
    expect(siteKind("https://self-signed.badssl.com/", { code: "net::ERR_CERT_AUTHORITY_INVALID" })).toBe("certificate");
    for (const code of ["net::ERR_CONNECTION_REFUSED", "net::ERR_NAME_NOT_RESOLVED", "net::ERR_TIMED_OUT"]) {
      expect(siteKind("https://docs.rs/", { code })).toBe("none");
      expect(siteKind("http://localhost:5173/", { code })).toBe("none");
    }
  });

  it("says the certificate in a warning, never with the lock", () => {
    const mark = siteMark("certificate");
    expect(mark).toEqual({ icon: "shield-alert", tone: "warning", word: "siteCertificate" });
    expect(w.t(mark.word)).toBe("Certificate not valid");
  });
});

describe("the address bar's site mark", () => {
  it("is no lock on an https page whose certificate failed, but a certificate warning", async () => {
    await start(backend(world({ tabs: [person(1, { url: "https://expired.badssl.com/", title: "", loadError: "net::ERR_CERT_DATE_INVALID" })] })));
    expect(badges()).toEqual([{ text: "Certificate not valid", tone: "warning", icon: "shield-alert" }]);
  });

  it("is none on an https page that did not load for another reason", async () => {
    await start(backend(world({ tabs: [person(1, { url: "https://docs.rs/", loadError: "net::ERR_CONNECTION_REFUSED" })] })));
    expect(badges()).toEqual([]);
  });

  it("is none for an https address the engine refused before the page moved, and comes back with a page that loads", async () => {
    await start(backend(world({ tabs: [person(1), person(2, { url: "https://docs.rs/" })] }), {
      "page.open": () => { throw new Error("browser.open: could not open https://no.test/: net::ERR_NAME_NOT_RESOLVED"); },
    }));
    await send(strip(), "select", { key: "t2" });
    expect(badges().map((b) => b.text)).toEqual(["Secure"]);
    await send(field(), "submit", { value: "https://no.test/" });
    await vi.waitFor(() => { expect(shell.one("ui-empty").props.title).toBe("This page did not load"); });
    expect(badges()).toEqual([]);
    await send(strip(), "select", { key: "t1" });
    expect(badges().map((b) => b.text)).toEqual(["Local"]);
  });
});

describe("the site mark beside a link's address waiting in the bar", () => {
  const onDocs = () => world({ tabs: [person(1, { url: "https://docs.rs/" })] });
  const marks = () => badges().map((b) => b.text);

  it("is none while the bar holds another address than the page's, and comes back once the person types", async () => {
    await start(backend(onDocs()), { open: "http://localhost:1234" });
    expect(field().props.value).toBe("http://localhost:1234");
    expect(marks()).toEqual([]);
    await send(field(), "input", { value: "https://docs.rs/" });
    expect(marks()).toEqual(["Secure"]);
  });

  it("arrives over a page already shown, and stays when the link's address is the page's own", async () => {
    await start(backend(onDocs()));
    expect(marks()).toEqual(["Secure"]);
    shell.context({ open: "http://localhost:1234/" });
    await settled();
    expect(marks()).toEqual([]);
    shell.context({ open: "https://docs.rs" });
    await settled();
    expect(field().props.value).toBe("https://docs.rs");
    expect(marks()).toEqual(["Secure"]);
  });
});
