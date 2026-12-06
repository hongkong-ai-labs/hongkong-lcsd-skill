# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-06

### Added

- `hklcsd facilities` over 53 published facility layers: beaches, swimming pools,
  barbecue sites, dog gardens, inclusive parks for pets, playgrounds, jogging tracks,
  outdoor fitness equipment, tennis courts, basketball, volleyball and netball courts,
  all soccer, rugby, hockey, cricket and baseball pitches, skateparks, sports climbing,
  fitness rooms, sports centres, holiday camps and more.
- `hklcsd venues`: 629 venues with official opening hours, phone, fax, email and page
  URL.
- `hklcsd pools`: live admission figures per pool — capacity, current bathers, allowed
  admission and utilisation — plus `--min-use` to find the quietest or the most crowded.
- `hklcsd pool-detail`: pool dimensions and depths, barrier-free access, winter session
  times and the weekly cleansing weekday for all 45 public pools.
- `hklcsd beaches` and `hklcsd beach-history`: EPD water quality grading, an advisory
  block for beaches rated Poor or worse, and per-beach sampling history with E. coli
  counts.
- `hklcsd bookings`: live free SmartPLAY sessions for tennis, badminton, basketball and
  volleyball.
- `hklcsd programmes`: community recreation and sports programmes with fee, quota,
  places left, age range and enrolment window.
- `hklcsd attendance`: yearly visitors per gazetted beach, with published remarks such
  as "Lifeguard services not available".
- `hklcsd layers` and `hklcsd catalogue`: the local layer catalogue, and what LCSD
  publishes on data.gov.hk right now.
- MCP server (`hklcsd mcp`, `hklcsd-mcp`) over stdio and streamable HTTP, with ten
  `hk_lcsd_` tools.
- `notes/PROTOCOL.md` documenting every endpoint and payload quirk, and
  `notes/CSDI.md` listing the 64 LCSD spatial dataset ids.

### Notes

- Parsers are pure and fixture-driven, so the test suite runs offline.
- Decimal and degrees-minutes-seconds coordinates are both supported; the plain-array
  layers publish `22-26-29` while the GeoJSON layers publish decimals.
