# Cedar DNS

Domain registration for small businesses that do not have an IT person.

- `src/` customer dashboard (React)
- `server/` API and the nightly renewal job
- `docs/` pricing, support and research notes

The dashboard talks to `/api`. DNS changes go to our own nameservers, `ns1.cedardns.example` and `ns2.cedardns.example`.
