# Workspace use cases

What people asked for and the workspace that served them, for Papote's workspace configurator. Start from the closest case and adapt it to what the person answered; never build a part they did not ask for. Plugin ids are examples: take the real ones from papote__search_plugins. "Power plugin" is the workspace's own plugin in `.papote/plugin` (papote__guide with plugin `papote`).

There are ten cases, in two shapes.

Seven short cases come first, each under a `##` heading. Each gives: what the person says; the open questions that narrowed it; the data to ask for (never a placeholder); plugins; what the power plugin holds; what runs on its own; outside services and language models; the workspace's agents; the Dashboard.

Three full pages follow them, added when Papote is built: A software project, Personal budget, Trip planning. They are the pages people read in Papote's repository (`docs/use-cases/`), unchanged, so they speak to the person. Read them this way:
- Each page starts at a `#` heading, its title. The `##` headings under it are that page's parts, not other cases.
- "You" is the person. "The Assistant" is the agent that sets the workspace up: the one reading this.
- The parts hold what a short case holds. "What to ask" is what the person says. "What the Assistant will ask" holds the open questions, and its "Have ready" the data to ask for. "What the workspace gets" holds the plugins and the power plugin. "Agents and outside services" holds the language models too. "Start small" is the order to build in when the person wants the whole case.
- A "notification in Papote's bell" is the power plugin's `notify`.
- A relative link in a page points to a file of that repository: it opens nothing here.

In every case, a timer that "runs on its own" is in the power plugin's backend. It runs only while Papote is open and, after Papote restarts, only once something has started that backend: an agent working in the workspace, a call from one of its views or commands, or opening the workspace when the plugin has a `shell.status` item with a `handler`. Say so to the person.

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

