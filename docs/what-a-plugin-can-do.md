# What a plugin can and cannot do

A plugin adds tabs, tools and sometimes agents to Papote. This page says what stops a plugin from doing harm, and what does not. For the full design, see the [threat model](../.papote/wiki/security/threat-model.md) and the [plugin sandbox](../.papote/wiki/security/plugin-sandbox.md). To report a way round these limits, see [SECURITY.md](../SECURITY.md).

## The short version

- Most plugins are **sandboxed**. A plugin's code runs in a sealed box and reaches only the folders, hosts, programs and secrets you granted when you added it.
- **Programs a plugin runs are not sandboxed.** They run as you.
- A **power plugin** with a native backend has **no sandbox at all**. Add one only if you trust its author, or wrote it yourself.

## What a sandboxed plugin can reach

A plugin's backend is a WebAssembly component, run by Papote's own runner. It has no access to your computer except through what the runner gives it:

| Thing | What the plugin gets |
|---|---|
| **Files** | Only the folders in its grant. A path outside them does not exist for the plugin. It can never be granted Papote's own data folder, except its own data and cache folders. |
| **Network** | Only the hosts in its grant. Every redirect is checked again, and a name that resolves to your own machine or a private address is refused. |
| **Programs** | Only programs you granted by name, found at a path Papote recorded when the plugin was added. |
| **Secrets** | Only the secrets it declared. It normally uses one by reference and never sees the value. Every direct read is logged. |
| **Other plugins** | Nothing. Each plugin runs in its own process and its own data folder, per workspace. |
| **Papote itself** | Not the connection token, and not your other conversations or the model's keys. |

The views of an ordinary plugin are drawn from a fixed set of Papote's own components. Such a plugin cannot put its own HTML or script in the window.

Every request a plugin makes through the runner is recorded in Activity, and refusals are shown.

## Permissions

What a plugin may do is a list of **items**, each written `kind:target`. A target is a value or a pattern. Each plugin has two lists in each workspace:

- **Granted**: what its code may reach, with no question asked.
- **Blocked**: what you said **Never** to. It is refused at once, with no card, and only you can unblock it.

When both lists cover an access, the more specific one wins, and Blocked wins a tie. You see and change both lists on the plugin's page.

Every item has a **size**, shown on the add card and on each row:

| Item | What it allows | Size |
|---|---|---|
| `program` | Run a program as you | Medium. Large for a shell, an interpreter, `docker`, `kubectl`, `ssh`, `sudo`, and for any program |
| `files.read`, `files.cache` | Read a folder; keep cache files in one | Small |
| `files.write` | Write in a folder | Medium in the workspace and the plugin's own data and cache folders; large anywhere else |
| `network`, `page`, `embed` | Connect to a host; open its pages; show it in a frame | Small for one host; large for a pattern such as `*` |
| `secret` | Use one of the plugin's own secrets | Medium |
| `capability` | A Papote feature such as `terminal`, `run` or `browser` | Large, except `clipboard.write` and `capture.window`, which are small |
| `tool` | Call one of the plugin's tools | Small, unless the plugin says more. You can change the size in Settings |

A plugin can only state sizes for its own tools. The sizes of the other items come from a table Papote ships, which you can edit, and which no workspace can change.

When you add a plugin, its card lists what it asks for, each with its size and a checkbox. What you tick is granted. An update that asks for more shows a card again.

## Approval levels: what the agent may do without asking

Permissions limit a plugin's code. An **approval level** limits the **agent**: it decides whether a tool call, a program, or adding a permission to a plugin goes ahead, asks you first, or is refused.

| Answer | Meaning |
|---|---|
| **Allow** | Done with no card |
| **Ask** | A card first; the turn waits |
| **Deny** | Refused with no card |

Papote has four levels: **Ask every**, **Ask for shells**, **Only most important** (the default) and **Never ask**. You can edit them and make your own, in Settings › Agents. A level is a list of rules, and the first one that matches answers.

Two rules cannot be changed:

- An agent can never give a plugin a **large** permission without showing you a card, at any level.
- An agent can never delete a workspace without a card.

A **Blocked** item stays refused whatever the level says. A plugin's own question to you (a confirmation it asks) is always shown, even at **Never ask**.

A level and the size table are kept on your computer and are never read from a workspace folder, so a repository you clone cannot change what an agent may do without asking.

## What is not protected

These are known and accepted. Knowing them helps you decide what to add.

- **A program a plugin runs is not sandboxed.** There is no wall around programs on any operating system. A granted program runs as you, with your files, your other repositories and your keys. The add card says **can run commands as you**. Papote checks the name, the recorded path and the folder it starts in, not what the program then does. An agent or a `git pull` can change what a script such as `pnpm dev` runs.
- **`HTTPS_PROXY` is advisory.** Papote points a program at its own checking proxy through the `HTTPS_PROXY` family of variables, but a program may ignore them and connect directly. A network grant therefore does not stop a granted program reaching other hosts.
- **A `tcp://` grant opens a side channel through DNS.** A plugin with a `tcp://` entry may look up names, and those lookups are not checked. It could carry data out in the names it asks for. Without a `tcp://` entry a plugin cannot look up names at all.
- **A power plugin with a native backend has no sandbox.** It is a program in any language that runs as you, and its permissions are recorded but not enforced. Its interface code can also run in Papote's own window and change what you see. Papote guards the connection token and the confirmation cards, but a determined power plugin can still read and change the rest of the window. Only a plugin you confirm as a power plugin can do this, and the add card says so. The plugin you write for yourself is the intended use.
- **A wildcard host can reach names anyone can register.** A grant such as `https://*.example.com` can include hosts under that domain that someone else controls. Every wildcard host is large, so you see it on the add card.
- **Permissions are granted when you add the plugin.** What you tick on the add card is granted all at once.
- **Malware running as you is outside this model.** Anything that runs as your operating system user can read Papote's memory, database and workspace files.
- **Papote's runner and the engine under it (wasmtime) are trusted.** A flaw in either breaks the sandbox. If you find one, report it.

## What this means for you

- Read the add card. Look at the sizes, the programs, and whether it says **power plugin**.
- Be most careful with large items: shells, interpreters, `docker`, `ssh`, and wildcard hosts.
- Block what you do not want, on the plugin's page. A Blocked item is never asked about again.
- Install plugins from sources you trust. Third-party plugins are outside what the Papote team supports.
