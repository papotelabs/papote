# Personal budget

You want to know where your money goes each month without filling in a spreadsheet by hand. This page shows a workspace that reads your bank statements, files each expense in your own categories and tells you when one runs over.

## What to ask

Create a workspace from a new folder, then write in the chat:

> I want to follow my spending.

Or:

> Help me with my budget. My bank gives me a CSV each month.

## What the Assistant will ask

- Which bank, and how you get your statements: CSV, PDF, or an app.
- The categories you think in (rent, groceries, restaurants...).
- A monthly limit for each category.
- Who shares the account.

Have ready: the last three months of statements as files, and your categories with their limits. The workspace is built on those real statements. It never starts from sample rows or a made-up budget.

## What the workspace gets

Plugins that come with Papote: Files and Dashboard.

The workspace's own plugin (a power plugin) holds the rest:

- A tool `import_statement` that reads your bank's CSV or PDF format into `data/transactions.json`, skipping lines already imported, so the same statement can be dropped twice.
- A tool `month_summary`: spending per category for a month.
- A Budget tab: each category's spending against its limit.
- A Dashboard panel, "This month".

These names are examples. The Assistant builds the parts you asked for and leaves out the rest.

## What runs on its own

A timer in the plugin's backend watches an `inbox/` folder. When you save a new statement there, it imports it. When a category passes 80% of its limit, you get a notification in Papote's bell. The timer runs only while Papote is open and, after you restart Papote, only once you use this workspace again.

## Agents and outside services

- A local model through Ollama sorts a payee the rules do not know yet, so your bank data stays on your computer. You confirm each new rule, and the rules are kept in `data/rules.json`. Ollama has to be installed and running; Papote's Ollama plugin (experimental) shows whether it is.
- One agent, `budget`, on the fast tier. It imports, files expenses, and answers questions such as "How much did I spend on restaurants in March?"

No other outside service is needed. The `budget` agent runs on the provider you chose, like any agent, so what it reads to answer goes to that provider.

## Dashboard

- The "This month" panel from the workspace's own plugin.
- A todo list of the payees still to categorise.

## Start small

Ask for the import and the Budget tab first, with one real statement. Check that the categories look right. Then add the limits and the 80% notification, then the `inbox/` timer, and the local model once unknown payees start to pile up.
