# Panel de monitoreo (tkhlty.loperstack.com)

What Healthy PC reports to when a client's PC is enrolled (`src-tauri/src/tools/monitor.rs`).
PHP 8.1+ with SQLite, for a shared hosting without a VPS.

- `api.php` — what the app calls: `enroll` (client code → a token for the PC), `report`, `doc` (the technician's report), `leave`.
- `index.php` — the panel: clients and their codes, each PC's semáforo, history, alerts and reports; settings for the alert e-mails.
- `cron.php` — every 15 minutes from the hosting's cron: PCs silent for 2 days, and old history. Command line only.
- `lib.php` — what they share: the database, what a report means (`judge`, `win_support`, same table as `src/core/winver.ts`), the alert e-mails (SMTP over TLS).
- `data/` — the SQLite database; the web never serves it.

No secrets in these files. The first visit asks for the key in `data/clave-inicial.txt` (written by the server, readable from the hosting's file manager) and sets the panel's password; the mailbox and its password are entered in Ajustes and kept in the database.

Deploy: upload these files to the site's `public_html` (keep `data/` and its `.htaccess`), and add the cron
`*/15 * * * * /usr/bin/php ~/domains/<site>/public_html/cron.php`.
