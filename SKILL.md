---
name: hongkong-lcsd-skill
description: Hong Kong LCSD facilities — beaches and beach water quality, live swimming-pool occupancy, parks, pitches, barbecue sites, venues with opening hours, and SmartPLAY bookings. Use for any question about Hong Kong public pools, beaches, parks or LCSD leisure facilities.
license: MIT
---

# Hong Kong LCSD facilities, beaches, pools and parks

`hklcsd` is a Rust CLI and MCP server for the Leisure and Cultural Services
Department's published data, the Environmental Protection Department's beach water
quality grading, and SmartPLAY's live booking availability. It needs no API key and
no account. It is an independent, unofficial project and is not affiliated with the
LCSD, the EPD or the HKSAR Government.

Use it when the user asks about:

- how busy a public swimming pool is **right now**, or which pool is quietest nearby
- pool facilities, depths, winter sessions, or which weekday a pool closes for
  weekly cleansing
- beach water quality — the current grade, whether EPD advises against swimming, or
  how a beach has graded through the year
- public beaches: location, lifeguard hours, facilities, shark nets, attendance
- parks, gardens, promenades, barbecue sites, dog gardens, playgrounds
- sports facilities: tennis courts, pitches, skateparks, basketball and volleyball
  courts, fitness rooms, jogging tracks
- official opening hours and phone numbers for any LCSD venue, including libraries,
  museums and sports centres
- free bookable SmartPLAY slots, or community recreation programmes with places left

## Before first use

Run `scripts/ensure-binary.sh` from the skill directory:

```console
$ bash scripts/ensure-binary.sh
/Users/you/.local/bin/hklcsd
```

It prints the absolute path of a working binary. Use that path for every command,
or capture it once:

```bash
BIN="$(bash scripts/ensure-binary.sh)"
```

It checks, in order: `$HKLCSD_BIN`, `hklcsd` on `PATH`, `scripts/install.sh`, then
`cargo build --release --locked` in the repo root.

## Commands

```
hklcsd layers                     # what facility layers exist
hklcsd facilities "Victoria Park" # search everything
hklcsd venues "Golden Beach"      # official opening hours and phone
hklcsd pools --open               # live occupancy, every pool
hklcsd pool-detail "Kennedy Town" # depths, sessions, cleansing weekday
hklcsd beaches                    # EPD water quality grading
hklcsd beach-history "Repulse Bay"
hklcsd bookings tennis            # live free SmartPLAY slots
hklcsd programmes --district "Sha Tin" --places
hklcsd attendance "Deep Water Bay" # yearly visitors
hklcsd catalogue                  # what data.gov.hk publishes for LCSD
hklcsd mcp                        # MCP server on stdio
```

Every command takes `--json` (except `layers`, `catalogue`) for machine-readable
output. `--lang zh` returns Chinese names where LCSD publishes them.

## Recipes

**"Which pool is quietest right now?"** — occupancy is live, so sort by utilisation:

```bash
BIN="$(bash scripts/ensure-binary.sh)"
"$BIN" pools --open --sort quietest --limit 5
```

`--sort busiest` answers the opposite question. Neither needs `jq`.

**"Is it safe to swim at X?"** — a grade alone is not the answer: report the current
grade, and note that EPD only publishes beaches graded Fair or above, so absence from
the feed is not a closure notice.

```bash
"$BIN" beaches --advisory        # only what needs a warning
"$BIN" beach-history GB          # sample-by-sample with E. coli counts
```

`beach-history` accepts a name (`"Repulse Bay"`) or an EPD report code (`GB`, `REP`).
The code form also reaches beaches the current feed omits, because the grading report
pages are addressable directly.

**"Where can I play tennis this weekend?"** — sessions are live and carry the number
of free courts:

```bash
"$BIN" bookings tennis --district "Sha Tin"
```

**"What time does the pool open?"** — `venues` carries the official hours text,
which embeds seasonal rules; do not try to summarise it into a single time.

```bash
"$BIN" venues "Victoria Park Swimming Pool"
```

## MCP tools

Ten tools, all prefixed `hk_lcsd_`:

| Tool | Use |
|---|---|
| `hk_lcsd_facilities` | Search any facility layer by text, district, group or layer; rank by distance with `lat`/`lon` |
| `hk_lcsd_layers` | List layer codes when you do not know the code for a facility type |
| `hk_lcsd_venues` | Official opening hours, phone, fax, email, page URL |
| `hk_lcsd_pools_live` | Live capacity, bathers, free places, utilisation per pool |
| `hk_lcsd_pool_detail` | Depths, dimensions, barrier-free access, sessions, cleansing weekday |
| `hk_lcsd_beach_quality` | EPD grading with an advisory block for Poor and worse |
| `hk_lcsd_beach_history` | One beach's sampling dates with grades and E. coli counts |
| `hk_lcsd_bookings` | Live free SmartPLAY slots |
| `hk_lcsd_programmes` | Programmes with fee, quota, places left, enrolment window |
| `hk_lcsd_beach_attendance` | Yearly visitors per beach |

Register the stdio server:

```bash
claude mcp add hklcsd -- "$(bash scripts/ensure-binary.sh | sed 's/hklcsd$/hklcsd-mcp/')"
```

Or serve streamable HTTP (a bearer token is required off loopback):

```bash
"$BIN" mcp --bind 127.0.0.1:8791
"$BIN" mcp --bind 0.0.0.0:8791 --token "$TOKEN"
```

## What the data actually is

Accuracy matters more than completeness here, so know the limits:

- **Pool occupancy is undocumented.** It comes from an HTML table LCSD embeds in an
  iframe, refreshed every 60 seconds. There is no JSON endpoint. If the page layout
  changes, `pools` fails loudly with "the occupancy page layout changed" rather than
  returning nothing.
- **Beach passes are weekly, not hourly.** `beaches` shows the latest grading, not
  live water. Grades are Good / Fair / Poor / Very Poor (EPD numbers them 1–4).
- **The EPD feed is partial by design.** It lists only beaches graded Fair or above,
  plus any advisory. Never read a missing beach as "closed".
- **Opening hours are free text** with seasonal and public-holiday rules baked in.
  Quote them; do not reduce them to a single opening time.
- **Coordinates are two formats.** Most plain-array layers publish degrees-minutes-
  seconds (`22-26-29`); the GeoJSON layers publish decimals. The parser handles both.
  Every venue layer is fully geocoded; the only ungeocoded file is the per-room
  fitness-equipment list, which is why `--geocoded` (and `geocoded_only` over MCP)
  excludes it and returns 100% located rows.
- **Attendance statistics lag.** The CSV's latest year is usually the last complete
  calendar year, not the current one.

## Attribution

Facility, venue, booking and attendance data © Leisure and Cultural Services
Department, HKSAR Government, via data.gov.hk. Beach water quality © Environmental
Protection Department. Cite the department, not this tool, when the user needs a
source.
