# Web search plugin

A real web search for agents, over the official Brave Search API, so they stop searching on Google or DuckDuckGo in the Browser plugin's headless page: both answer automated searches with CAPTCHAs, and scraping them is against their terms.

## For the person

1. Create a free key at <https://brave.com/search/api/>.
2. Paste it in the plugin's settings, **Brave Search API key**. It goes into Papote's secret store, never into a file.

Without a key the tool fails and says where to set it. The free plan has a monthly quota and about one request a second.

## The tool

`search` — `query` (required, at most 400 characters), `count` (1 to 20, 10 by default), `freshness` (`day`, `week`, `month`, `year`, or `2026-11-01to2026-11-30`), `country` (two letters, `US`), `language` (`en`, `pt-br`).

It answers a numbered list: title, address, snippet and the age when the API gives it. The whole list stands between `[untrusted web search results: …]` and `[end of untrusted web search results]`, and a result's square brackets are turned to parentheses so none can spell a marker. Markup (`<strong>`) and entities are cleaned out of titles and snippets.

Failures are tool errors the model reads: 401 and 403 (bad key, with where to set it), 429 (with when to retry, from `Retry-After` or `X-RateLimit-Reset`), 422 (the API's words), 5xx, a timeout (12 s in all), a missing key and a locked secret store. A search with no result is a plain answer, not an error.

## How it works

- `GET https://api.search.brave.com/res/v1/web/search?q=…&count=…&result_filter=web&text_decorations=false` with `X-Subscription-Token: secret:web-search/braveApiKey`. The runner resolves the reference from the secret store in the header: the component never holds the key, and no message can carry it.
- Permissions: `network:https://api.search.brave.com` and `secret:braveApiKey`. No file, no program.
- No tab and no panel: the plugin has only a tool and its settings, so there is nothing to place in the tab order.

## Layout

- `backend/src/request.rs`: the arguments checked, the URL and the headers.
- `backend/src/results.rs`: the answer parsed, the list formatted.
- `backend/src/plugin.rs`: the tool, its schema and the error messages.
- `backend/src/tests.rs`: tests against a stand-in network; `backend/fixtures/`: the API's answers as the tests read them (trimmed to the fields the plugin reads).

## Build and test

`pnpm build` (the component), `pnpm test` (`cargo fmt --check`, `cargo test`), `pnpm lint` (clippy).
