# Trip planning

Your bookings are spread across emails and PDFs, and the places you want to see are in your head or in a note. This page shows a workspace that keeps the whole trip in one place, day by day, on a map and in a calendar.

## What to ask

Create a workspace from a new folder, then write in the chat:

> Organise our trip to Japan.

Or:

> Plan my journeys.

## What the Assistant will ask

- The dates, and who travels.
- The budget and the pace: how much in a day.
- What you love and what you avoid.
- The bookings already made.
- How you travel: train, car, plane, on foot.

Have ready: the confirmation emails or PDFs of what is booked, and the places you already want to see. The itinerary is built from those. It never starts from invented days or sample places.

## What the workspace gets

Plugins that come with Papote: Map, Calendar, Files, Browser and Dashboard. Map, Calendar and Browser are experimental, so turn on Settings › Experimental › Experimental plugins first, or the Assistant cannot add them. The Map keeps pins with a name and a note on OpenStreetMap tiles. The Calendar keeps the workspace's own events and syncs with no outside calendar. The Browser lets agents read web pages.

When the bookings are in your mail, the Email plugin can read them. It is read only, and it is in Papote's repository but not among the plugins the installer carries today.

The workspace's own plugin (a power plugin) holds the rest:

- The itinerary, in `data/trip.json`.
- A tool `add_booking` that reads a confirmation and adds it to the trip.
- A tool `day_plan` for one day of the trip.
- A tool `travel_time` between two places, through a routing API.
- A Trip tab, day by day.
- A budget panel for the Dashboard.

These names are examples. The Assistant builds what you asked for and nothing more.

## What runs on its own

Each morning of the trip, a timer in the plugin's backend checks the coming days: opening hours, and the weather through a public API. When something changes, you get a notification in Papote's bell. The check runs only while Papote is open on your computer and, after you restart Papote, only once you use this workspace again.

## Agents and outside services

- Places go on the Map as pins, and bookings into the Calendar.
- One agent, `guide`, on the balanced tier. It fills each day from your places and your pace.
- Outside services: a routing API for travel times and a public weather API, both reached from the plugin's backend. Which ones is decided with you.

## Dashboard

- Next steps to book.
- Spend so far, from the budget panel.
- The Map's Places panel.

## Start small

Ask for the Trip tab first, filled from the bookings you already have. Then pin the places you want to see on the Map and let `guide` draft the free days. Add travel times, the morning check and the weather once the plan has settled.
