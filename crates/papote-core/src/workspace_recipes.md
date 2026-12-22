# Workspace use cases

What people asked for and the workspace that served them, for Papote's workspace configurator. Start from the closest case and adapt it to what the person answered; never build a part they did not ask for. Plugin ids are examples: take the real ones from papote__search_plugins. "Power plugin" is the workspace's own plugin in `.papote/plugin` (papote__guide with plugin `papote`).

Each case gives: what the person says; the open questions that narrowed it; the data to ask for (never a placeholder); plugins; what the power plugin holds; what runs on its own; outside services and language models; the workspace's agents; the Dashboard.

## Personal budget
- **Says**: "I want to follow my spending", "help me with my budget".
- **Ask**: which bank and how they get their statements (CSV, PDF, an app); the categories they think in; a monthly limit per category; who shares the account.
- **Data**: the last three months of statements as files; their categories and limits.
- **Plugins**: Files, Dashboard.
- **Power plugin**: tools `import_statement` (reads the bank's CSV or PDF format into `data/transactions.json`, skipping lines already imported) and `month_summary`; a Budget tab (spending per category against its limit) and a Dashboard panel "This month".
- **Runs on its own**: a timer that watches an `inbox/` folder for new statements and imports them, with a `notify` when a category passes 80% of its limit.
- **Outside, models**: categorising an unknown payee with a local model through Ollama (private data stays on the computer), the person confirming new rules, which are kept in `data/rules.json`.
- **Agents**: `budget` (tier fast): imports, files, answers "how much on restaurants in March?".
- **Dashboard**: the "This month" panel, todos for the payees left to categorise.

## Groceries and meal planning
- **Says**: "plan our meals", "make my shopping list".
- **Ask**: how many people, diets and dislikes, the shop(s) they use and whether they order online, how far ahead they plan, which recipes they already cook.
- **Data**: their usual recipes (links, photos or text), the shop's aisles if they care about order.
- **Plugins**: Files, Dashboard, Calendar, Browser (to read recipe pages).
- **Power plugin**: recipes kept as JSON with ingredients; tools `plan_week`, `shopping_list` (merges quantities, sorted by aisle); a Week tab; a Dashboard panel with the list, ticked from the phone-sized view.
- **Runs on its own**: each Friday a timer drafts next week's plan and list, and tells the person.
- **Outside, models**: recipe pages read with the Browser plugin and turned into structured recipes by an agent; the shop's online cart only when the person asks and the shop has an API.
- **Agents**: `chef` (tier balanced): proposes meals from what is liked, in season and already in the cupboard.
- **Dashboard**: shopping list panel, the week's meals, the Calendar.

## Inbox triage
- **Says**: "I drown in email", "tell me what matters in my mail".
- **Ask**: which mailboxes; what counts as urgent; senders that always matter; what they do with invoices, newsletters, requests; whether replies should be drafted.
- **Data**: the account connected by the person (Settings › Connected accounts); a few example messages of each kind they name.
- **Plugins**: Email (read only), Dashboard, Calendar.
- **Power plugin**: tool `triage` storing each message's class and a one-line summary in `data/triage.json`; a Today tab; a panel "Needs you".
- **Runs on its own**: a timer every 30 minutes reads new mail, classifies it and sends a `notify` for an urgent one; dates found in mail go to the Calendar after the person confirms.
- **Outside, models**: classification by a fast model (an agent of tier fast, or Ollama to keep mail local); summaries of long threads by a stronger tier.
- **Agents**: `mail` (tier balanced): answers "what did the bank ask?", drafts replies in the conversation for the person to send.
- **Dashboard**: "Needs you" panel, today's events.

## Job search
- **Says**: "help me find a job", "track my applications".
- **Ask**: the role, places and salary sought; the sites they search; their CV; the applications already sent; deadlines.
- **Data**: their CV file; the list of applications so far (even rough); the search URLs they use.
- **Plugins**: Files, Browser, Calendar, Dashboard.
- **Power plugin**: applications in `data/applications.json` with stages; a Kanban tab; tools `add_offer` (from a URL), `follow_up_due`.
- **Runs on its own**: a daily timer reading the saved searches for new offers, scoring them against the CV and listing the best; a reminder to follow up a week after each application.
- **Outside, models**: offer pages read with the Browser plugin; a cover letter drafted per offer by a best-tier agent from the real CV.
- **Agents**: `recruiter` (tier best): scores offers, drafts letters and answers to interview questions.
- **Dashboard**: pipeline counts, follow-ups due, interview dates.

## Trip planning
- **Says**: "organise our trip to Japan", "plan my journeys".
- **Ask**: dates, travellers, budget, pace, what they love and avoid, bookings already made, how they travel.
- **Data**: confirmation emails or PDFs of what is booked; places they already want to see.
- **Plugins**: Map, Calendar, Files, Browser, Dashboard (and Email when bookings are in mail).
- **Power plugin**: an itinerary in `data/trip.json`; tools `add_booking` (from a confirmation), `day_plan`, `travel_time` between two places through a routing API; a Trip tab day by day; a budget panel.
- **Runs on its own**: a check each morning of the trip's coming days (opening hours, weather through a public API) with a `notify` when something changes.
- **Outside, models**: places pinned on the Map; bookings put in the Calendar; an agent fills each day from the places and the pace.
- **Agents**: `guide` (tier balanced).
- **Dashboard**: next steps to book, spend so far, the Map.

## Content and social posting
- **Says**: "I want to post regularly", "manage my newsletter".
- **Ask**: which channels, the audience, frequency, the tone (examples of past posts they liked), where ideas come from, who approves.
- **Data**: ten past posts; the list of topics; the brand words to use and avoid.
- **Plugins**: Files, Calendar, Dashboard, Browser.
- **Power plugin**: posts as Markdown in `posts/` with a state; a Calendar of publication; tools `draft_post`, `schedule`; a publishing call to the channel's API (key in a `secret` setting) only once the person approves each post.
- **Runs on its own**: a weekly timer proposing next week's drafts from the idea list; a reminder the day a post is due.
- **Outside, models**: drafting by a best-tier agent in the person's tone; images from a model API when asked; the channel's API.
- **Agents**: `editor` (tier best).
- **Dashboard**: drafts awaiting approval, the publication calendar.

## Small business: quotes and invoices
- **Says**: "I make my quotes in Word", "follow who has paid".
- **Ask**: what they sell and at what price; their legal mentions; how they send quotes; payment terms; their accounting tool.
- **Data**: their price list, company details, the last quotes and invoices, the client list.
- **Plugins**: Files, Dashboard, Calendar, Email.
- **Power plugin**: clients and products in JSON; tools `quote`, `invoice` producing HTML and PDF from the person's own layout; a Clients tab; numbering that never repeats.
- **Runs on its own**: a daily check of unpaid invoices past their term, with a reminder drafted for the person to send; payment emails matched to invoices.
- **Outside, models**: the accounting tool's API or its import format; an agent turning "quote Dupont 3 days of training" into a quote.
- **Agents**: `office` (tier balanced).
- **Dashboard**: unpaid total, invoices due, this month's revenue.

## Research and reading watch
- **Says**: "keep me up to date on X", "summarise papers for me".
- **Ask**: the topics and the people or sources they trust, how deep, how often, what they do with what they read.
- **Data**: the feeds, sites or search queries; papers or notes they already have.
- **Plugins**: Browser, Files, Wiki, Dashboard.
- **Power plugin**: tool `fetch_sources` (RSS, arXiv, sites' APIs) into `data/items.json`, deduplicated; a Reading tab; a panel "New this week".
- **Runs on its own**: a daily fetch and a weekly digest written into the Wiki.
- **Outside, models**: ranking by a fast model, summaries and the digest by a best-tier agent, a local model through Ollama for bulk embedding when there are thousands of items.
- **Agents**: `analyst` (tier best).
- **Dashboard**: new items, the latest digest.

## Home and family organisation
- **Says**: "organise the house", "who does what at home".
- **Ask**: the people and their schedules, recurring chores and appointments, documents to keep (insurance, warranties), deadlines.
- **Data**: the chores and who does them; the documents' scans; the dates (taxes, school, renewals).
- **Plugins**: Calendar, Dashboard, Files.
- **Power plugin**: chores in JSON with rotation; documents indexed with expiry dates; a Home tab; tool `whats_due`.
- **Runs on its own**: a weekly rotation of chores; a `notify` a month before a document expires.
- **Outside, models**: an agent extracting dates and amounts from scanned documents.
- **Agents**: `home` (tier fast).
- **Dashboard**: this week's chores, deadlines.

## A software project
- **Says**: "work on my app", gives a repository.
- **Ask**: the stack, how it is run and tested, where it is deployed, the issue tracker, what they want done first.
- **Data**: the repository (cloned or opened), access to the tracker.
- **Plugins**: Git, Files, Runner, the language's plugin (Rust, TypeScript…), Terminal, Browser, Docker when it is containerised, Security, Dashboard.
- **Power plugin**: what the project lacks in Papote: a tool reading the tracker's API, a panel of open issues, a deploy status.
- **Runs on its own**: the dev server and tests as Runner scripts; a timer polling CI status.
- **Outside, models**: the tracker and CI APIs; MCP servers the person names.
- **Agents**: the language plugin's agents are already there; add only a project-specific one (`release`, `support`).
- **Dashboard**: diagnostics, runs, issues, conversations needing the person.
