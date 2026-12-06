# Hong Kong LCSD — verified source protocol

Everything here was verified against the live endpoints on 2026-12-06 (HKT).
Anything not in this file is not implemented. Nothing here needs an API key.

## 1. Facility layers (the core)

```
https://www.lcsd.gov.hk/datagovhk/facility/facility-<code>.json
```

- `lcsd.gov.hk` 301-redirects to `www.lcsd.gov.hk`; follow redirects.
- Enumerate the catalogue at runtime (not hardcoded):
  `https://data.gov.hk/en-data/api/3/action/package_search?q=organization:hk-lcsd&rows=200`
  → 124 datasets; the facility ones are `hk-lcsd-facility-facility-<code>` and their
  first resource `url` is the JSON file above.

### Two payload shapes

**Shape A — plain array** (most codes). Keys are `District_en/_cn`, `Name_en/_cn`,
`Address_en/_cn`, `Latitude`, `Longitude`, `Phone`, plus some of
`Facilities_*`, `Ancillary_facilities_*`, `Opening_hours_*`, `Remarks_*`, `Court_no_*`,
`Maintenance_day_*`, `Photo_1..4`, `GIHS`.

**Shape B — GeoJSON `FeatureCollection`** (`beaches`, `swimming-pools`, `camps`,
`water-sports-centres`, `ipfp`). Properties are UPPERCASE:
`NAME_EN`, `NAME_TC`, `ADDRESS_EN`, `ADDRESS_TC`, `LATITUDE`, `LONGITUDE`,
`NORTHING`, `EASTING`, `LASTUPDATE` (e.g. `2022-05-18 16:11:11`), plus filler
`SEARCH01_EN`, `NSEARCH01_EN` … `NSEARCH06_*` (`N.A.` where unused; `NSEARCH06_*`
sometimes carries the LCSD page URL).

### Quirks that break a naive parser

- `facility-fw.json` (fitness walking tracks) and `facility-ws.json` (wedding
  venues) start with a UTF-8 **BOM** — decode `utf-8-sig`.
- `fw` and `ws` use a **third key dialect**: `Title_en`/`Title_tc`/`Title_sc`,
  `Venue_name_en`, `District_en` is a bare name (`Southern`) not a district-area
  string. They carry `Route_en` (track length, calories) and `HowToAccess_en`
  (MTR/bus/minibus directions) with `<br>` separators.
- Chinese keys are inconsistently `_cn` (shape A) vs `_TC` (shape B); `facility-tc`
  has `Court_no_b5`/`Remarks_b5` (b5 = Big5 name for Traditional Chinese).
- `Latitude`/`Longitude` are **strings** in shape A, numbers in shape B, and in most
  shape-A layers they are **degrees-minutes-seconds** (`22-26-29`, `114-12-16`), not
  decimals. Parse both; skip the row's coordinates when empty rather than defaulting
  to 0. 1,838 of the sampled rows are DMS, so a plain `f64` parse silently drops the
  great majority of geocodes.
- `facility-fiteqmt.json` is the only file with **no coordinates at all** (1,925 rows
  of equipment keyed by room). Every other layer is 99–100% geocoded, so it is
  excluded from geocoded searches rather than counted as missing data.
- `facility-fit.json` (fitness rooms) actually holds **two** resources at the same
  code: the venue list (with `Size_en`) and a second equipment list keyed by
  `Equipment_en`/`No_of_set`/`Room_No`/`Shared_with_persons_with_disabilities`.
  Treat the equipment file as a separate dataset, never merge by index.
- Empty strings and `N.A.` are both "no value".

### Known facility codes (56 files, 2026-12)

`ar` archery ranges · `bbp` baseball pitches (natural turf) · `bbqs` barbecue sites ·
`beaches` · `bg` bowling greens · `bkbc` basketball courts (free outdoor) ·
`bkbcvenue` available basketball sessions · `bmtc` badminton courts (free outdoor) ·
`bmtcvenue` available badminton sessions · `bvbc` beach volleyball courts ·
`cgatp` cricket ground (artificial turf) · `cgf` cricket ground (free) ·
`cgntp` cricket ground (natural turf) · `cpr` children's play rooms ·
`ctg` cycling tracks and grounds · `dgpg` dog gardens / pet gardens ·
`fit` fitness rooms (+ equipment file) · `fw` fitness walking tracks (BOM) ·
`gbc` gateball courts · `hbc` handball courts · `hc` holiday camps ·
`hgatp` hockey grounds (artificial turf) · `hssp5` 5-a-side hard-surface soccer ·
`hssp7` 7-a-side hard-surface soccer · `ipfp` inclusive park for pets ·
`jtft` jogging tracks and fitness trails · `mbp` model boat pools ·
`mcpa` model car play areas · `nbc` netball courts · `oat` open air theatres ·
`ofe` outdoor fitness equipment · `ottt` outdoor table tennis tables ·
`pefac` play equipment for all children · `rhc` roller hockey court ·
`rpatp` rugby pitches (artificial turf) · `rpntp` rugby pitches (natural turf) ·
`rsr` roller skating rinks · `rst` road safety towns · `sbg` skateboard grounds ·
`sc` sports centres · `scf` sports climbing facilities · `sg` sports grounds ·
`sp` skateparks · `sp11atp` 11-a-side soccer (artificial turf) ·
`sp11ntp` 11-a-side soccer (natural turf) · `sp7atp` 7-a-side soccer (artificial) ·
`sp7ntp` 7-a-side soccer (natural) · `swimming-pools` · `tc` tennis courts ·
`tcvenue` available tennis sessions · `tpc` tennis practice courts ·
`tsp` available turf soccer sessions · `vbc` volleyball courts (free outdoor) ·
`vbcvenue` available volleyball sessions · `ws` leisure venues for weddings (BOM).

## 2. Venues (one row per venue, with hours and contact)

```
https://www.lcsd.gov.hk/datagovhk/venue/venue.json
```

629 records. Keys: `Name_en/_cn`, `Category_en/_cn`, `Address_*`, `District_*`,
`Phone`, `Fax`, `Email`, `URL_en/_cn`, `OpeningHour_*`, `ClosedOn_*`,
`PublicHolidayOpeningHour_*`, `Remark_*`. **No coordinates** — join to a facility
layer by name. Categories and counts: `Gardens, Recreation Grounds and Parks` 214,
`Sports Centres and Indoor Sports Facilities` 116, `Beaches and Swimming Pools` 88,
`Library` 70, `Major Parks` 35, `Sports Grounds` 25, `District Leisure Services
Office` 18, `Museums and Visual Arts Centres` 17, `Performing Arts Venues` 16,
`Ticketing Network` 15, `Water Sports Centres` 5, `Holiday Camps and Recreation
Centres` 5, `Stadia` 2, `Riding School` 2, `Headquarters` 1.

Opening hours are free text with embedded seasonal rules, e.g. a beach:
`Apr., May, Sept. & Oct.: 9am - 6pm  Jun. to Aug.: ...  Nov. to Mar.: 8am - 5pm`.

## 3. Parks, zoos and gardens (better than the facility layer)

```
https://portal.csdi.gov.hk/csdi-webpage/file-api?dataset_id=lcsd_rcd_1629267205215_19292&format=geojson&layer_name=PARKS
```

124 features, `properties` include `NameEN`, `AddressEN`, `DistrictEN`,
`FacilityTypeEN` (comma-joined: `PROMENADE,SMART FITNESS STATION`),
`OpeningHoursEN`, `TelephoneEN`, `WebsiteEN`, `LATITUDE`, `LONGITUDE`.
`format=csv|kml|gml|geopackage|fgdb` also work; no `layer_name` needed for the
dataset-level geojson. Every LCSD CSDI dataset follows the same URL shape with its
own `datasetId` (64 of them, listed in `notes/CSDI.md`), and each also exposes
OGC WFS at
`https://portal.csdi.gov.hk/server/services/common/<datasetId>/MapServer/WFSServer`
(`request=GetFeature&typeNames=<LAYER>&outputFormat=GeoJSON&srsName=EPSG:4326`,
`count` max 10000).

## 4. Beach water quality (EPD)

```
https://cd.epic.epd.gov.hk/beachpsi/en/beach2.rss   (also /tc/, /sc/)
```

Short feed — **only beaches graded Good or above plus any advisory** appear
(6 items on 2026-12-06). `pubDate` is the grading date. Each `item`:
`<title>Casam Beach water quality was rated as Good(Grade 1)</title>`,
`<link>…/gradingreport/CAS/?lang=en</link>`, and a `<description>` holding an
escaped HTML table with HK1980 northing/easting and DMS lat/long. The grade word
in the title is the authoritative value; `Grade 1..4` maps to
Good / Fair / Poor / Very Poor.

Per-beach detail page `…/gradingreport/<CODE>/?lang=en` embeds JS arrays:

- `arrayOfDates = ['Jan-05', …]` and `arrayOfDates` are MM-DD of the **current year**.
- `arrayOfData = [2,1,1,…]` — the grade per sampling date (1 Good … 4 Very Poor).
- `countGood`, `countFair`, `countPoor`, `countVeryPoor` — year-to-date tallies.
- `data_test_original = ['Year', <E. coli per 100 ml>, …]` — geometric mean per
  sampling date; aligned index-for-index with `arrayOfDates`.

Yearly history CSV: `https://cd.epic.epd.gov.hk/beachpsi/en/beach-historical-data-<YYYY>-en.csv`.
Annual report PDF: `https://epd.gov.hk/epd/sites/default/files/epd/english/environmentinhk/water/beach_quality/files/bwq_report_<YYYY>.pdf`.
A `-tc-` / `-sc-` variant of every path gives Traditional / Simplified Chinese.

## 5. Real-time pool occupancy (undocumented but stable HTML)

Linked from LCSD as "Real-time admission figures":
`https://www.lcsd.gov.hk/en/facilities/facilitieslist/aquatics/beach/swim-admission-figure.html`
which is just an `<iframe>` around

```
https://lcsd-swimming.xports.cn/swimming-pool-page?language=en
```

Plain server-rendered HTML, `<meta http-equiv="refresh" content="60">`. One row per
pool: `District` (rowspan-grouped), `Name of Swimming Pool`, `Status`
(`Open` / `Closed` / `Annual Maintenance`), `Maximum Capacity`,
`Number of Current Admission`, `Allowed Admission`. Non-open rows carry a colspan
"Please contact the officer-in-charge" cell instead of numbers. `?language=tc`
gives Chinese. This is the only place occupancy exists — there is no JSON endpoint
and no API key. Parse the table, do not scrape the iframe wrapper.

## 6. Pool details, opening hours and cleansing days

```
https://www.lcsd.gov.hk/clpss/en/webApp/Swimming.do?dist=loc<1..18>
https://www.lcsd.gov.hk/clpss/en/webApp/Swimming.do?swpId=<1..45>
```

The district page lists every pool in that district as one HTML block:
`Address`, `Phone No.`, `Facilities` (indoor/outdoor pools with length × width ×
depth, jacuzzi, training pool; `*` = heated, `^` = pool lift), `Barrier Free
Facilities`, `Public Coaching Area`, `Winter Opening Schedule` (three sessions with
session breaks and indoor/outdoor maintenance windows), and
`Weekly Cleansing Operation` — a weekday plus the holiday-rescheduled weekday in
brackets, e.g. `Every Wednesday (Thursday ※)`.

`swpId` numbering is **not** the same as the facility JSON order; always take pool
names from the facility JSON and details from the district page (or a `swpId`
lookup), never by index.

## 7. Booking availability (SmartPLAY, live)

```
https://data.smartplay.lcsd.gov.hk/rest/cms/api/v1/publ/contents/open-data/<slug>/file
```

Verified slugs: `tennis`, `badminton`, `basketball`, `volleyball`,
`activity-prog`. `squash`, `table-tennis`, `soccer` return 404 at the time of
writing — probe, do not assume. Payload is a JSON array of available sessions:

`District_Name_EN/_TC`, `Venue_Name_EN/_TC`, `Venue_Address_EN/_TC`,
`Venue_Phone_No.`, `Venue_Latitude`, `Venue_Longitude` (strings),
`Facility_Type_Name_EN` (e.g. `Tennis Court (NT)`), `Facility_Location_Name_EN`,
`Available_Date` (YYYY-MM-DD), `Session_Start_Time`, `Session_End_Time` (HH:MM),
`Available_Courts`.

`activity-prog` is a different shape: one row per programme with `ACTIVITY_NO`,
`EN_PGM_NAME`/`TC_PGM_NAME`, `EN_ACT_TYPE_NAME`, `EN_DISTRICT`, `PGM_START_DATE`,
`PGM_END_DATE`, `EN_DAY`, `PGM_START_TIME`/`PGM_END_TIME`, `EN_VENUE`,
`EN_TARGET_GRP`, `MIN_AGE`/`MAX_AGE`, `FEE`, `QUOTA`, `PLACES_LEFT`,
`ENROL_METHOD` (`WALKIN`, ballot or open enrolment), the four enrolment/ballot
date fields, `EN_NOTES`, `EN_URL`. ~6000 rows — filter server-agnostically after
fetch.

## 8. Statistics (CSV, UTF-16 sometimes)

- Beach attendance: `https://www.lcsd.gov.hk/datagovhk/stats/lcsd_beaches_attd.csv`
  — UTF-8 with BOM, CRLF, columns `Year,District_en,District_tc,District_sc,
  Venue_en,Venue_tc,Venue_sc,Attendance,Remarks_*`. Attendance has trailing
  spaces. `Remarks_en` flags e.g. `Lifeguard services not available`.
- Swimming pool attendance: `…/stats/lcsd_swimming_pool_attd.csv`
- Water dispensers: `…/fac-wd/lcsd_wd_en.csv`, SmartPLAY self-service kiosks:
  `…/fac-ssk/ssk_en.csv` — both **UTF-16LE with BOM**; decode accordingly, and the
  header has trailing spaces before the comma.

## 9. Events (already covered elsewhere)

`https://www.lcsd.gov.hk/datagovhk/event/events.xml`, `eventDates.xml`,
`holiday.xml` (XML), URBTIX batches at
`https://fs-open-1304240968.cos.ap-hongkong.myqcloud.com/prod/gprd/URBTIX_eventBatch_YYYYMMDD.xml`.
The `hongkong-events-skill` repo already consumes the LCSD cultural feed — do not
duplicate it here; link to it instead.

## 10. What does not exist

- No LCSD API key, no JSON for pool occupancy, no JSON for opening schedules.
- No geocoded venue list (`venue.json` has no coordinates).
- No real-time beach lifeguard/shark-net status feed: that lives only in the
  beach detail HTML (`Lifeguard service hours`, `#` = not open for swimming,
  `+` = shark prevention net provided) and press releases.
- `data.gov.hk` HTML dataset pages render resource rows by JS; use the CKAN API
  (`/en-data/api/3/action/package_search`) instead of fetching the page.
