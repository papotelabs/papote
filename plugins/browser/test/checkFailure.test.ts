// What the URL check panel says of a failed check (views/panel/checkFailure.ts): each shape of the
// core's words that reaches it, in plain words without the address, the original kept for Details.

import { describe, expect, it } from "vitest";
import { said } from "../views/panel/checkFailure.ts";
import { words, type Key } from "../views/panel/urlWords.ts";

const failed = (message: string) => said({ kind: "failed", message });

describe("a failed check, in plain words", () => {
  it.each([
    ["could not open http://h/: net::ERR_CONNECTION_REFUSED", "downRefused"],
    ["could not open http://h/: net::ERR_NAME_NOT_RESOLVED", "downNoSite"],
    ["could not open http://h/: net::ERR_INTERNET_DISCONNECTED", "downOffline"],
    ["could not open https://h/: net::ERR_CERT_AUTHORITY_INVALID", "downCertificate"],
    ["could not open http://h:6000/: net::ERR_UNSAFE_PORT", "downPort"],
    ["could not open http://h/: net::ERR_BLOCKED_BY_CLIENT", "downBlocked"],
    ["could not open http://h/: net::ERR_ABORTED", "downUnreachable"],
    ["could not open http://h/: net::ERR_TIMED_OUT", "downTimeout"],
    ["http://h/ did not finish loading within 10 s; `read` and `logs` show how far it got", "downTimeout"],
    ["the page closed while it loaded", "downOther"],
    ["could not open http://h/: the origin rules blocked not-an-address: not listed", "downBlocked"],
  ] as const)("says %s as %s, the original behind Details", (message, key) => {
    const s = failed(message);
    expect(s).toEqual({ key, values: {}, details: message });
    const text = words("en").t(s.key as Key, s.values);
    expect(text).not.toContain("http://h");
    expect(text).not.toContain("{");
  });

  it("names the host a redirect leads to, and takes the backend's timeout as one whatever its words", () => {
    expect(failed("could not open http://h/: the origin rules blocked https://sso.test:8443/x?y=1: not listed")).toMatchObject({ key: "downLeads", values: { host: "sso.test:8443" } });
    expect(said({ kind: "timeout", message: "" })).toEqual({ key: "downTimeout", values: {}, details: null });
    expect(said({ kind: "unreadable", message: "" })).toEqual({ key: "badAnswer", values: {}, details: null });
  });
});
