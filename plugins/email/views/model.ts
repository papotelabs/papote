// The backend's `overview` answer, checked before the tab draws it: the Google and Microsoft
// accounts granted to the plugin and the IMAP servers set in its settings. A field of the wrong
// type drops that entry, never the whole answer.

export interface Mailbox {
  /** What the tools take as `account`: `google/me@gmail.com`, `imap/1`. */
  account: string;
  provider: "google" | "microsoft" | "imap";
  label: string;
  /** A connected account's state (`ready`, `needsSignIn`…); absent for an IMAP server. */
  status?: string;
  /** An IMAP server's `host:port`. */
  server?: string;
}

export interface Overview {
  mailboxes: Mailbox[];
  /** Why the accounts could not be listed, in the backend's words. */
  problem?: string;
  /** The problem's code: `accounts-off` when Papote's connected accounts are turned off, else the
   * refusal's own (`store-locked`, `unavailable`…). */
  problemCode?: string;
}

const PROVIDERS = new Set(["google", "microsoft", "imap"]);

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

function mailboxOf(v: unknown): Mailbox | null {
  if (!isRecord(v)) return null;
  const { account, provider, label, status, host, port } = v;
  if (typeof account !== "string" || typeof provider !== "string" || !PROVIDERS.has(provider)) return null;
  const box: Mailbox = { account, provider: provider as Mailbox["provider"], label: typeof label === "string" && label !== "" ? label : account };
  if (typeof status === "string") box.status = status;
  if (typeof host === "string") box.server = typeof port === "number" ? `${host}:${port}` : host;
  return box;
}

/** The answer as an overview; null when it is not one. */
export function overviewOf(v: unknown): Overview | null {
  if (!isRecord(v) || !Array.isArray(v.accounts)) return null;
  const mailboxes = v.accounts.map(mailboxOf).filter((m): m is Mailbox => m !== null);
  const out: Overview = { mailboxes };
  if (typeof v.problem === "string") out.problem = v.problem;
  if (typeof v.problemCode === "string") out.problemCode = v.problemCode;
  return out;
}

/** How a mailbox's state looks: a `ui-status` state and icon. */
export function statusLook(box: Mailbox): { state: "succeeded" | "running" | "failed" | "idle"; icon: string } {
  if (box.provider === "imap") return { state: "idle", icon: "server" };
  switch (box.status) {
    case "ready":
      return { state: "succeeded", icon: "circle-check" };
    case "expiresSoon":
    case "connecting":
      return { state: "running", icon: "clock" };
    default:
      return { state: "failed", icon: "circle-alert" };
  }
}
