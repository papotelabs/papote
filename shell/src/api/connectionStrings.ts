// The words of the connection (api/connection.ts): why it is down or retrying, and what a request
// that cannot be sent says. English catalogue in the pattern of state/signInStrings.ts.

import { catalogue } from "../state/catalog";

const EN = {
  "request.notConnected": "Not connected to Papote's backend.",
  "request.noSocket": "No socket.",
  "request.notSent": "The request could not be sent.",
  "request.timeout": "No answer to {method} came in time.",
  "dropped.stopped": "The connection was stopped.",
  "dropped.lost": "The connection to Papote's backend was lost.",
  "retry.socket": "The socket could not be opened.",
  "retry.lost": "The connection was lost.",
  "retry.refused": "The backend refused or did not answer.",
  "session.checking": "Checking the session.",
  "session.refused": "The backend refused the session.",
  "key.refused": "The remote backend did not accept the connection: it may be down, or the access key was refused",
  "key.change": "Change the access key",
  "key.retryNow": "Retry now",
  "api.mismatch": "This shell speaks API {api}; the backend does not. Update Papote.",
} as const;

export type ConnectionStringKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const cnt = catalogue(EN).t;
