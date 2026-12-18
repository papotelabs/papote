# Monitor

Shows what Papote itself costs the computer: its server and every process it started, their CPU and memory over time, and the disk space its data takes. It adds a Monitor tab, alerts, Dashboard panels, and agent tools; it only reads, and never stops a process or deletes a file.

## Dashboard panels

- **Papote's health**: CPU, memory and the data folder's drive at a glance, with the first alert that holds.
- **Papote's CPU** and **Papote's memory**: the total now and a sparkline (10 minutes in one column, an hour with the top process from two), amber while their alert holds.
- **Papote's disk**: free space on the data folder's drive and the data folder's size.
- **Monitor's alerts**: every alert that holds, each with its culprit and a link to it, or "All normal".

Each panel reads only what it shows, slowly (alerts every 10 s, the rest every minute), and nothing while it is hidden.
