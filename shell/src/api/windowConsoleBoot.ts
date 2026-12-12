// Imported first by main.tsx: ES modules run in import order, so the console is wrapped before
// any other module of the shell is evaluated and their early errors are caught too.

import { installWindowConsole } from "./windowConsole";

/** The main frame's reporter (a no-op elsewhere); main.tsx attaches the connection to it. */
export const windowConsole = installWindowConsole();
