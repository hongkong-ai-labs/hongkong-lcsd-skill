# hongkong-lcsd-skill

Hong Kong LCSD facilities — beaches, swimming pools, parks, pitches, venues and
SmartPLAY bookings — as a CLI and an MCP server.

No API key, no account. Every command reads an official endpoint: the LCSD
`datagovhk` facility files, data.gov.hk's CKAN API, the CSDI spatial portal, the
EPD beach grading feed and SmartPLAY's live availability.

```console
$ hklcsd pools --open
28 pools (28 open) — live as of the fetch

POOL                                         DISTRICT              CAP     IN    FREE  USE%
Kennedy Town Swimming Pool                   Central and Western   364     48     316   13%
Sun Yat Sen Memorial Park Swimming Pool      Central and Western  1041     51     990    5%
Morrison Hill Swimming Pool                  Wan Chai              900     71     829    8%
```

## Install

```sh
sh scripts/install.sh          # downloads the release asset for this platform
```

Or build it:

```sh
cargo install --path . --locked
```

Agents should call `scripts/ensure-binary.sh`, which prints one absolute path.

## What you can ask it

| Command | Answers |
|---|---|
| `hklcsd facilities` | Beaches, pools, parks, barbecue sites, dog gardens, tennis courts, pitches, skateparks, playgrounds, fitness rooms, jogging tracks — 53 layers |
| `hklcsd venues` | Official opening hours, phone, fax, email for 629 venues |
| `hklcsd pools` | **Live** occupancy: capacity, bathers, free places, utilisation |
| `hklcsd pool-detail` | Pool depths and dimensions, winter sessions, weekly cleansing weekday |
| `hklcsd beaches` | EPD water quality grade per beach, with advisories called out |
| `hklcsd beach-history` | One beach's year: every sampling date, grade and E. coli count |
| `hklcsd bookings` | Live free SmartPLAY slots for tennis, badminton, basketball, volleyball |
| `hklcsd programmes` | Community programmes with fee, quota, places left, enrolment window |
| `hklcsd attendance` | Yearly visitors per gazetted beach |
| `hklcsd catalogue` | What LCSD datasets data.gov.hk publishes right now |
| `hklcsd layers` | The facility layer codes this build knows |

Add `--json` to any query for machine-readable output, `--lang zh` for Chinese names.

```console
$ hklcsd beaches
ADVISORY — EPD rates these Poor or worse:
  ! Silverstrand Beach — Poor

6 beaches graded Fri, 04 Dec 2026 14:03:01:
```

## MCP

```sh
hklcsd mcp                      # stdio
hklcsd mcp --bind 127.0.0.1:8791   # streamable HTTP
```

Ten tools, all prefixed `hk_lcsd_`. See [SKILL.md](SKILL.md) for the table.

## Data notes

The interesting parts are documented in [notes/PROTOCOL.md](notes/PROTOCOL.md):
every endpoint, the three payload dialects, the DMS coordinates, the BOMs, and
which of it is undocumented. [notes/CSDI.md](notes/CSDI.md) lists the 64 LCSD
spatial dataset ids for the CSDI file API and OGC WFS.

Two limits worth repeating:

- Pool occupancy is scraped from an HTML table LCSD refreshes every 60 seconds.
  There is no JSON API for it. If LCSD changes the layout, the command fails with a
  clear message rather than returning stale or empty data.
- The EPD beach feed lists only beaches graded Fair or above plus advisories, so a
  beach missing from it is not necessarily closed.

## Development

```sh
just check       # fmt, clippy -D warnings, tests
just test        # offline only — every parser is fixture-driven
just live        # smoke the live endpoints
```

Parsers are pure and tested against fixtures captured from the real endpoints, so
`cargo test` makes no network calls.

## Licence and attribution

MIT. Facility, venue, booking and attendance data © Leisure and Cultural Services
Department, HKSAR Government, via data.gov.hk. Beach water quality © Environmental
Protection Department.

Unofficial project; not affiliated with the LCSD, the EPD or the HKSAR Government.
