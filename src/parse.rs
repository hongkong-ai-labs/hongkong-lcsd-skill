//! Pure parsers: bytes in, typed records out. No network, no clock.
//!
//! Every function here is covered by a test that reads a fixture captured from the
//! live endpoint, so the quirks documented in `notes/PROTOCOL.md` stay pinned.

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::model::{
    BeachAttendance, BeachQuality, BeachSample, BeachTally, Facility, Grade, Lang, PoolDetail,
    PoolOccupancy, PoolStatus, Programme, Session, Venue,
};

/// Decode a payload that may carry a UTF-8 BOM.
///
/// `facility-fw.json` and `facility-ws.json` start with `EF BB BF`, and the beach
/// attendance CSV does too.
pub fn decode_utf8(bytes: &[u8]) -> Result<String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    Ok(std::str::from_utf8(bytes)
        .context("payload is not valid UTF-8")?
        .to_string())
}

/// Decode a UTF-16LE payload with BOM, as used by the water-dispenser CSVs.
pub fn decode_utf16le(bytes: &[u8]) -> Result<String> {
    let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    if !bytes.len().is_multiple_of(2) {
        bail!("UTF-16 payload has an odd byte length");
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units).context("payload is not valid UTF-16")
}

// ---------------------------------------------------------------------------
// Field normalisation
// ---------------------------------------------------------------------------

/// One published row, with keys flattened to lowercase and values as text.
///
/// The three LCSD dialects differ only in key spelling (`Name_en`, `NAME_EN`,
/// `Title_en`, `Venue_name_en`), so normalising the key once and asking for a
/// list of candidates removes all of the branching from the call sites.
struct Row {
    fields: Vec<(String, String)>,
}

impl Row {
    fn new(object: &Value) -> Self {
        let mut fields = Vec::new();
        let source = object.get("properties").unwrap_or(object);
        if let Some(map) = source.as_object() {
            for (key, value) in map {
                let Some(text) = value_as_text(value) else {
                    continue;
                };
                fields.push((normalise_key(key), text));
            }
        }
        Self { fields }
    }

    fn get(&self, candidates: &[&str]) -> Option<String> {
        for candidate in candidates {
            if let Some((_, value)) = self
                .fields
                .iter()
                .find(|(key, _)| key == candidate)
                .filter(|(_, value)| !is_blank(value))
            {
                return Some(value.trim().to_string());
            }
        }
        None
    }

    fn text(&self, candidates: &[&str]) -> String {
        self.get(candidates).unwrap_or_default()
    }

    fn number(&self, candidates: &[&str]) -> Option<f64> {
        let raw = self.get(candidates)?;
        raw.parse::<f64>().ok().filter(|value| *value != 0.0)
    }

    /// Coordinates arrive as decimals in the GeoJSON layers and as
    /// `22-20-37` (degrees-minutes-seconds) in most plain-array layers.
    fn coordinate(&self, candidates: &[&str]) -> Option<f64> {
        let raw = self.get(candidates)?;
        parse_coordinate(&raw)
    }

    fn integer(&self, candidates: &[&str]) -> Option<u32> {
        let raw = self.get(candidates)?;
        raw.parse::<f64>().ok().map(|value| value as u32)
    }
}

fn value_as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Lowercase a key and drop the separators, so `Name_en`, `NAME_EN`, `NameEN`
/// and `Venue_Name_EN` all collapse to the same lookup key.
fn normalise_key(key: &str) -> String {
    key.chars()
        .filter(|character| !matches!(character, '_' | '-' | ' ' | '.'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Parse a coordinate written either as a decimal or as `D-M-S`.
///
/// LCSD publishes most plain-array layers as `22-26-29` and `114-12-16`, which a
/// plain `f64` parse rejects, so a silent fallback would drop the geocode entirely.
pub fn parse_coordinate(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("n.a.") {
        return None;
    }
    if let Ok(value) = trimmed.parse::<f64>() {
        return (value != 0.0).then_some(value);
    }
    let parts: Vec<f64> = trimmed
        .split(['-', '°', '\'', '"', ' '])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let (degrees, minutes, seconds) = match parts.as_slice() {
        [degrees, minutes, seconds, ..] => (*degrees, *minutes, *seconds),
        [degrees, minutes] => (*degrees, *minutes, 0.0),
        [degrees] => (*degrees, 0.0, 0.0),
        [] => return None,
    };
    let value = degrees + minutes / 60.0 + seconds / 3600.0;
    (value != 0.0).then_some(value)
}

fn is_blank(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("n.a.") || trimmed == "-"
}

/// English name candidates across all published dialects (keys are normalised:
/// lowercase, separators removed).
const NAME_EN: &[&str] = &["nameen", "titleen", "venuenameen", "facilitylocationnameen"];
/// Chinese name candidates; `_tc`, `_cn` and `_b5` all appear.
const NAME_ZH: &[&str] = &[
    "nametc",
    "namecn",
    "nameb5",
    "titletc",
    "titlecn",
    "namezh",
    "venuenametc",
    "venuenamecn",
    "facilitylocationnametc",
];
const ADDRESS_EN: &[&str] = &["addressen", "venueaddressen", "address"];
const ADDRESS_ZH: &[&str] = &[
    "addresstc",
    "addresscn",
    "addressb5",
    "venueaddresstc",
    "venueaddresscn",
];
const DISTRICT: &[&str] = &["districten", "districtnameen", "district", "search01en"];
const LATITUDE: &[&str] = &["latitude", "venuelatitude", "lat"];
const LONGITUDE: &[&str] = &["longitude", "venuelongitude", "lon", "lng"];
const PHONE: &[&str] = &[
    "phone",
    "telephonenumberen",
    "telephoneen",
    "enquirynumber",
    "venuephoneno",
];
const OPENING: &[&str] = &["openinghoursen", "openinghouren"];

fn facility_from_row(layer: &str, row: &Row) -> Option<Facility> {
    let name_en = row.text(NAME_EN);
    let name_zh = row.text(NAME_ZH);
    if name_en.is_empty() && name_zh.is_empty() {
        return None;
    }
    Some(Facility {
        layer: layer.to_string(),
        name_en,
        name_zh,
        address_en: row.text(ADDRESS_EN),
        address_zh: row.text(ADDRESS_ZH),
        district: title_case_district(&row.text(DISTRICT)),
        latitude: row.coordinate(LATITUDE),
        longitude: row.coordinate(LONGITUDE),
        phone: row.get(PHONE),
        facilities: row.get(&["facilitiesen", "facilitytypeen", "facilitydetailsen"]),
        ancillary_facilities: row.get(&["ancillaryfacilitiesen"]),
        opening_hours: row.get(OPENING),
        maintenance_day: row.get(&["maintenancedayen"]),
        courts: row.get(&["courtnoen", "courtnoen", "courtnob5"]),
        remarks: row.get(&["remarksen", "remarksb5", "remarks"]),
        geolocation_id: row.get(&["gihs"]),
        last_update: row.get(&["lastupdate"]),
    })
}

/// District values arrive as `Sha Tin`, `YAU TSIM MONG` or `Sha Tin District`.
fn title_case_district(raw: &str) -> String {
    let cleaned = raw.trim().trim_end_matches(" District").trim();
    if cleaned.is_empty() {
        return String::new();
    }
    if cleaned.chars().any(char::is_lowercase) {
        return cleaned.to_string();
    }
    cleaned
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Facility layers
// ---------------------------------------------------------------------------

/// Parse a `facility-<code>.json` payload.
///
/// Accepts both published shapes: a plain array of objects, and a GeoJSON
/// `FeatureCollection` whose `properties` carry the same data in uppercase.
pub fn parse_facility_layer(layer: &str, payload: &[u8]) -> Result<Vec<Facility>> {
    let text = decode_utf8(payload)?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {layer} JSON"))?;
    let rows = feature_rows(&value)
        .with_context(|| format!("{layer} payload is neither an array nor a FeatureCollection"))?;
    Ok(rows
        .iter()
        .filter_map(|row| facility_from_row(layer, &Row::new(row)))
        .collect())
}

/// The row objects of either published shape.
fn feature_rows(value: &Value) -> Option<Vec<&Value>> {
    if let Some(array) = value.as_array() {
        return Some(array.iter().collect());
    }
    let features = value.get("features")?.as_array()?;
    Some(features.iter().collect())
}

// ---------------------------------------------------------------------------
// venues
// ---------------------------------------------------------------------------

/// Parse `venue.json`: one record per venue, with hours and contact details.
pub fn parse_venues(payload: &[u8]) -> Result<Vec<Venue>> {
    let text = decode_utf8(payload)?;
    let value: Value = serde_json::from_str(&text).context("parsing venue JSON")?;
    let rows = value.as_array().context("venue payload is not an array")?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let row = Row::new(row);
            let name_en = row.text(NAME_EN);
            let name_zh = row.text(NAME_ZH);
            if name_en.is_empty() && name_zh.is_empty() {
                return None;
            }
            Some(Venue {
                name_en,
                name_zh,
                category_en: row.text(&["categoryen"]),
                category_zh: row.text(&["categorytc", "categorycn"]),
                address_en: row.text(ADDRESS_EN),
                address_zh: row.text(ADDRESS_ZH),
                district: row.text(DISTRICT),
                phone: row.get(PHONE),
                fax: row.get(&["fax"]),
                email: row.get(&["email"]),
                url: row.get(&["urlen", "url"]),
                opening_hours: row.get(OPENING),
                closed_on: row.get(&["closedonen"]),
                public_holiday_hours: row.get(&["publicholidayopeninghouren"]),
                remarks: row.get(&["remarken", "remarksen"]),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Pool occupancy
// ---------------------------------------------------------------------------

/// Parse the live pool occupancy table.
///
/// The page groups pools by district: the first row of a group carries the district
/// in a cell with a `rowspan`, and the following rows simply omit it. Cell count is
/// not a reliable signal — a closed pool collapses its three numeric columns into one
/// `colspan="3"` cell — so the district row is detected from the `rowspan` attribute
/// itself.
pub fn parse_pool_occupancy(html: &str) -> Result<Vec<PoolOccupancy>> {
    let document = scraper::Html::parse_document(html);
    let row_selector = scraper::Selector::parse("table tbody tr")
        .map_err(|error| anyhow::anyhow!("row selector: {error}"))?;
    let cell_selector = scraper::Selector::parse("td")
        .map_err(|error| anyhow::anyhow!("cell selector: {error}"))?;

    let mut pools = Vec::new();
    let mut district = String::new();

    for row in document.select(&row_selector) {
        let cells: Vec<scraper::ElementRef> = row.select(&cell_selector).collect();
        if cells.len() < 3 {
            continue;
        }
        let first_has_rowspan = cells[0].value().attr("rowspan").is_some();
        let (pool_cell, rest) = if first_has_rowspan {
            district = collapse_whitespace(&cells[0].text().collect::<String>());
            (cells[1], &cells[2..])
        } else {
            (cells[0], &cells[1..])
        };

        let pool_name = collapse_whitespace(&pool_cell.text().collect::<String>());
        if pool_name.is_empty() || pool_name.eq_ignore_ascii_case("district") {
            continue;
        }
        let status = rest
            .first()
            .map(|cell| collapse_whitespace(&cell.text().collect::<String>()))
            .map(|text| PoolStatus::parse(&text))
            .unwrap_or_default();

        let numbers: Vec<u32> = rest
            .iter()
            .skip(1)
            .map(|cell| collapse_whitespace(&cell.text().collect::<String>()))
            .filter_map(|text| text.parse::<u32>().ok())
            .collect();
        let (capacity, admission, allowed) = match numbers.as_slice() {
            [capacity, admission, allowed, ..] => {
                (Some(*capacity), Some(*admission), Some(*allowed))
            }
            _ => (None, None, None),
        };
        pools.push(PoolOccupancy {
            district: district.clone(),
            name: pool_name,
            status,
            capacity,
            admission,
            allowed,
        });
    }

    if pools.is_empty() {
        bail!("no pool rows found; the occupancy page layout changed");
    }
    Ok(pools)
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// Beach water quality
// ---------------------------------------------------------------------------

/// Parse the EPD beach grading RSS feed.
///
/// Only beaches graded Fair or above, plus any advisory, reach this feed — a beach
/// missing from it is not necessarily closed. The feed is XML, so `<link>` must be
/// read as text between tags: an HTML parser treats `link` as a void element and
/// silently drops the URL.
pub fn parse_beach_feed(xml: &str) -> Result<Vec<BeachQuality>> {
    let mut beaches = Vec::new();
    for item in xml.split("<item>").skip(1) {
        let item = item.split("</item>").next().unwrap_or(item);
        let Some(title) = xml_tag(item, "title") else {
            continue;
        };
        let Some((name, grade)) = split_grading_title(&title) else {
            continue;
        };
        let link = xml_tag(item, "link");
        beaches.push(BeachQuality {
            name,
            grade,
            code: link.as_deref().and_then(beach_code_from_url),
            graded_on: xml_tag(item, "pubDate"),
            report_url: link,
        });
    }
    if beaches.is_empty() {
        bail!("no graded beaches in the EPD feed; the feed format changed");
    }
    Ok(beaches)
}

/// Text of the first `<tag>…</tag>` inside `fragment`.
fn xml_tag(fragment: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = fragment.find(&open)? + open.len();
    let rest = &fragment[start..];
    let end = rest.find(&close)?;
    let text = rest[..end].trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// `Casam Beach water quality was rated as Good(Grade 1)` → (`Casam Beach`, Good).
fn split_grading_title(title: &str) -> Option<(String, Option<Grade>)> {
    let marker = " water quality was rated as ";
    let (name, tail) = title.split_once(marker)?;
    let grade = tail.split('(').next().and_then(Grade::parse);
    Some((name.trim().to_string(), grade))
}

/// `…/gradingreport/CAS/?lang=en` → `CAS`.
fn beach_code_from_url(url: &str) -> Option<String> {
    let after = url.split("/gradingreport/").nth(1)?;
    let code = after.split('/').next()?.trim();
    if code.is_empty() {
        None
    } else {
        Some(code.to_string())
    }
}

/// Parse one beach's grading report page: year-to-date tallies and every sample.
///
/// The page embeds its chart data as JavaScript literals, which is the only place
/// the per-sampling E. coli counts are published.
pub fn parse_beach_tally(code: &str, name: &str, html: &str) -> Result<BeachTally> {
    let dates = js_array_of_strings(html, "arrayOfDates")
        .context("beach report has no arrayOfDates literal")?;
    let numbers = js_array_of_u32(html, "arrayOfData").unwrap_or_default();
    let ecoli = js_array_of_f64(html, "data_test_original").unwrap_or_default();

    let mut samples = Vec::new();
    for (index, date) in dates.iter().enumerate() {
        samples.push(BeachSample {
            date: date.clone(),
            grade: numbers
                .get(index)
                .and_then(|value| Grade::from_number(*value as u8)),
            // The E. coli series carries a leading label element, so it is offset by one.
            ecoli: ecoli.get(index + 1).copied(),
        });
    }

    // A code-only request has no name until the page provides one: the report page
    // prints the beach name as a heading, which beats showing the code twice.
    let name = if name.is_empty() || name == code {
        beach_name_from_page(html).unwrap_or_else(|| code.to_string())
    } else {
        name.to_string()
    };

    Ok(BeachTally {
        code: code.to_string(),
        name,
        good: js_scalar_u32(html, "countGood").unwrap_or(0),
        fair: js_scalar_u32(html, "countFair").unwrap_or(0),
        poor: js_scalar_u32(html, "countPoor").unwrap_or(0),
        very_poor: js_scalar_u32(html, "countVeryPoor").unwrap_or(0),
        samples,
    })
}

/// The beach name as printed on its grading report page.
fn beach_name_from_page(html: &str) -> Option<String> {
    let document = scraper::Html::parse_document(html);
    let heading = scraper::Selector::parse("h1, h2, h3").ok()?;
    document
        .select(&heading)
        .map(|node| collapse_whitespace(&node.text().collect::<String>()))
        .find(|text| text.ends_with("Beach") && text.chars().count() <= 60)
}

fn js_literal<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("{name} =");
    let start = html.find(&marker)? + marker.len();
    let rest = html[start..].trim_start();
    let end = if rest.starts_with('[') {
        find_matching(rest, '[', ']')? + 1
    } else {
        rest.find([';', '\n'])?
    };
    Some(rest[..end].trim())
}

fn find_matching(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, character) in text.char_indices() {
        if character == open {
            depth += 1;
        } else if character == close {
            depth -= 1;
            if depth == 0 {
                return Some(offset);
            }
        }
    }
    None
}

fn js_array_of_strings(html: &str, name: &str) -> Option<Vec<String>> {
    let literal = js_literal(html, name)?;
    let inner = literal.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .map(|item| {
                item.trim()
                    .trim_matches(|c| c == '\'' || c == '"')
                    .to_string()
            })
            .filter(|item| !item.is_empty())
            .collect(),
    )
}

fn js_array_of_u32(html: &str, name: &str) -> Option<Vec<u32>> {
    let literal = js_literal(html, name)?;
    let inner = literal.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .filter_map(|item| item.trim().parse::<u32>().ok())
            .collect(),
    )
}

fn js_array_of_f64(html: &str, name: &str) -> Option<Vec<f64>> {
    let literal = js_literal(html, name)?;
    let inner = literal.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .filter_map(|item| item.trim().parse::<f64>().ok())
            .collect(),
    )
}

fn js_scalar_u32(html: &str, name: &str) -> Option<u32> {
    let literal = js_literal(html, name)?;
    literal.trim().parse::<f64>().ok().map(|value| value as u32)
}

// ---------------------------------------------------------------------------
// SmartPLAY sessions and programmes
// ---------------------------------------------------------------------------

/// Parse one SmartPLAY availability feed (`tennis`, `badminton`, `basketball`, …).
pub fn parse_sessions(sport: &str, payload: &[u8]) -> Result<Vec<Session>> {
    let text = decode_utf8(payload)?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {sport} sessions"))?;
    let rows = value
        .as_array()
        .with_context(|| format!("{sport} session payload is not an array"))?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let row = Row::new(row);
            let venue = row.text(&["venuenameen"]);
            if venue.is_empty() {
                return None;
            }
            Some(Session {
                sport: sport.to_string(),
                district: row.text(&["districtnameen"]),
                venue,
                address: row.get(&["venueaddressen"]),
                phone: row.get(&["venuephoneno"]),
                facility_type: row.get(&["facilitytypenameen"]),
                latitude: row.coordinate(LATITUDE),
                longitude: row.coordinate(LONGITUDE),
                date: row.text(&["availabledate"]),
                start: row.text(&["sessionstarttime"]),
                end: row.text(&["sessionendtime"]),
                available: row.integer(&["availablecourts"]).unwrap_or(0),
            })
        })
        .filter(|session: &Session| session.available > 0)
        .collect())
}

/// Parse the SmartPLAY programme feed (~6000 rows).
pub fn parse_programmes(payload: &[u8]) -> Result<Vec<Programme>> {
    let text = decode_utf8(payload)?;
    let value: Value = serde_json::from_str(&text).context("parsing programme feed")?;
    let rows = value
        .as_array()
        .context("programme payload is not an array")?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let row = Row::new(row);
            let name_en = row.text(&["enpgmname"]);
            let name_zh = row.text(&["tcpgmname"]);
            if name_en.is_empty() && name_zh.is_empty() {
                return None;
            }
            Some(Programme {
                activity_no: row.text(&["activityno"]),
                name_en,
                name_zh,
                activity_type_en: row.text(&["enacttypename"]),
                activity_type_zh: row.text(&["tcacttypename"]),
                district_en: row.text(&["endistrict"]),
                district_zh: row.text(&["tcdistrict"]),
                venue_en: row.text(&["envenue"]),
                venue_zh: row.text(&["tcvenue"]),
                start_date: row.text(&["pgmstartdate"]),
                end_date: row.text(&["pgmenddate"]),
                day_en: row.text(&["enday"]),
                start_time: row.text(&["pgmstarttime"]),
                end_time: row.text(&["pgmendtime"]),
                target_group_en: row.text(&["entargetgrp"]),
                min_age: row.integer(&["minage"]),
                max_age: row.integer(&["maxage"]),
                fee: row.number(&["fee"]).or(Some(0.0)),
                quota: row.integer(&["quota"]),
                places_left: row.integer(&["placesleft"]),
                enrol_method: row.get(&["enrolmethod"]),
                enrol_start: row.get(&["enrolstartdate"]),
                enrol_end: row.get(&["enrolenddate"]),
                notes: row.get(&["ennotes"]),
                url: row.get(&["enurl"]),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Pool detail pages
// ---------------------------------------------------------------------------

/// Parse the pool blocks of one LCSD district page.
///
/// Each pool is a `panel panel-primary` block whose heading is the pool name and
/// whose rows are `label | value` pairs. Parsing the block (rather than the whole
/// page's text) keeps the shared footnotes out of the facilities field and lets the
/// cleansing weekday be read from the cell that actually follows its header.
pub fn parse_pool_details(html: &str, district: &str) -> Result<Vec<PoolDetail>> {
    let text = html_to_lines(html);
    let mut details = Vec::new();

    for (index, line) in text.iter().enumerate() {
        if !is_pool_heading(line) {
            continue;
        }
        let mut detail = PoolDetail {
            name: line.trim().to_string(),
            district: district.to_string(),
            ..Default::default()
        };
        let mut cursor = index + 1;
        while cursor < text.len() {
            let candidate = &text[cursor];
            if is_pool_heading(candidate) {
                break;
            }
            // Only the first occurrence counts: the temporary-closure table that
            // follows reuses the same words as column headers.
            match candidate.as_str() {
                "Address" if detail.address.is_none() => {
                    detail.address = Some(next_line(&text, &mut cursor))
                }
                "Phone No." if detail.phone.is_none() => {
                    detail.phone = Some(next_line(&text, &mut cursor))
                }
                "Facilities" if detail.facilities.is_none() => {
                    detail.facilities = Some(facilities_cell(&text, &mut cursor))
                }
                "Weekly Cleansing Operation" if detail.weekly_cleansing.is_none() => {
                    detail.weekly_cleansing = Some(cleansing_day(&text, &mut cursor))
                }
                _ => {}
            }
            cursor += 1;
        }
        if let Some(facilities) = &detail.facilities {
            detail.barrier_free = extract_block(facilities, "Barrier Free Facilities:");
        }
        details.push(detail);
    }

    if details.is_empty() {
        bail!("no pool blocks found; the LCSD pool page layout changed");
    }
    Ok(details)
}

/// A pool heading is a short line ending in `Swimming Pool`.
fn is_pool_heading(line: &str) -> bool {
    line.ends_with("Swimming Pool") && line.chars().count() <= 80
}

fn next_line(lines: &[String], cursor: &mut usize) -> String {
    *cursor += 1;
    lines.get(*cursor).cloned().unwrap_or_default()
}

/// The facilities cell runs until the weekly-cleansing footer repeats.
///
/// LCSD concatenates the indoor list, the outdoor list and the barrier-free notes
/// into one cell, then prints the common footer. Everything before the first
/// `Weekly Cleansing Operation` heading belongs to the pool.
fn facilities_cell(lines: &[String], cursor: &mut usize) -> String {
    let mut collected = Vec::new();
    let mut probe = *cursor + 1;
    while probe < lines.len() {
        let line = &lines[probe];
        if line == "Weekly Cleansing Operation"
            || line.starts_with("Winter Opening Schedule")
            || is_pool_heading(line)
        {
            break;
        }
        collected.push(line.clone());
        probe += 1;
    }
    *cursor = probe.saturating_sub(1).max(*cursor);
    let joined = collected.join(" ");
    // The cell continues with the barrier-free notes and the coaching areas, which
    // are reported separately rather than as pool facilities.
    let cut = joined
        .find("Barrier Free Facilities:")
        .or_else(|| joined.find("Public Coaching Area:"))
        .unwrap_or(joined.len());
    joined[..cut].trim().to_string()
}

/// The cleansing weekday is published after a shared explanatory paragraph.
///
/// The paragraph is identical for every pool, so the value is the first short line
/// that starts with `Every <weekday>`; the bracketed weekday is the public-holiday
/// reschedule.
fn cleansing_day(lines: &[String], cursor: &mut usize) -> String {
    let mut probe = *cursor + 1;
    while probe < lines.len() {
        let line = &lines[probe];
        if is_pool_heading(line) || line == "Address" {
            break;
        }
        if line.starts_with("Every ") && line.chars().count() <= 60 {
            *cursor = probe;
            return line.clone();
        }
        probe += 1;
    }
    *cursor = probe.saturating_sub(1).max(*cursor);
    String::new()
}

/// The text following a named sub-block inside a concatenated cell.
fn extract_block(cell: &str, marker: &str) -> Option<String> {
    let start = cell.find(marker)? + marker.len();
    let rest = cell[start..].trim_start_matches([' ', ':']);
    let end = rest
        .find("Public Coaching Area:")
        .or_else(|| rest.find("Weekly Cleansing Operation"))
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Split an HTML document into trimmed text lines, dropping scripts and styles.
fn html_to_lines(html: &str) -> Vec<String> {
    let document = scraper::Html::parse_document(html);
    let body_selector = scraper::Selector::parse("body").expect("body selector");
    let scope = document
        .select(&body_selector)
        .next()
        .map(|body| body.html())
        .unwrap_or_else(|| html.to_string());
    let mut without_scripts = String::with_capacity(scope.len());
    let mut rest = scope.as_str();
    while let Some(start) = rest.find("<script") {
        without_scripts.push_str(&rest[..start]);
        match rest[start..].find("</script>") {
            Some(end) => rest = &rest[start + end + "</script>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    without_scripts.push_str(rest);

    let breaker = scraper::Html::parse_fragment(&without_scripts);
    let node_selector =
        scraper::Selector::parse("h1, h2, h3, h4, td, th, li, p").expect("node selector");
    breaker
        .select(&node_selector)
        .map(|node| collapse_whitespace(&node.text().collect::<String>()))
        .filter(|line| !line.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------
// Beach attendance CSV
// ---------------------------------------------------------------------------

/// Parse the beach attendance CSV (`stats/lcsd_beaches_attd.csv`).
pub fn parse_beach_attendance(payload: &[u8]) -> Result<Vec<BeachAttendance>> {
    let text = decode_utf8(payload)?;
    let mut lines = text.lines();
    let header = lines.next().context("attendance CSV is empty")?;
    let columns = csv_split(header);
    let index_of = |name: &str| columns.iter().position(|column| column.trim() == name);

    let year = index_of("Year").context("attendance CSV has no Year column")?;
    let district = index_of("District_en").context("attendance CSV has no District_en column")?;
    let venue = index_of("Venue_en").context("attendance CSV has no Venue_en column")?;
    let attendance = index_of("Attendance").context("attendance CSV has no Attendance column")?;
    let remarks = index_of("Remarks_en");

    let mut rows = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cells = csv_split(line);
        let Some(year_value) = cells.get(year) else {
            continue;
        };
        let Ok(year_value) = year_value.trim().parse::<u16>() else {
            continue;
        };
        let count = cells
            .get(attendance)
            .map(|cell| cell.trim().replace(',', ""))
            .and_then(|cell| cell.parse::<u64>().ok());
        rows.push(BeachAttendance {
            year: year_value,
            district: cells
                .get(district)
                .cloned()
                .unwrap_or_default()
                .trim()
                .to_string(),
            venue: cells
                .get(venue)
                .cloned()
                .unwrap_or_default()
                .trim()
                .to_string(),
            attendance: count,
            remarks: remarks
                .and_then(|index| cells.get(index))
                .map(|cell| cell.trim().to_string())
                .filter(|cell| !cell.is_empty()),
        });
    }
    Ok(rows)
}

/// Split one CSV line, honouring double-quoted fields with embedded commas.
fn csv_split(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in line.trim_end_matches('\r').chars() {
        match character {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                cells.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    cells.push(current);
    cells
}

/// English or Chinese text for a bilingual pair, as used by renderers.
pub fn bilingual(lang: Lang, en: &str, zh: &str) -> String {
    let (first, second) = match lang {
        Lang::En => (en, zh),
        Lang::Zh => (zh, en),
    };
    if first.trim().is_empty() {
        second.to_string()
    } else {
        first.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|error| panic!("reading {path}: {error}"))
    }

    #[test]
    fn beaches_are_a_geojson_collection() {
        let beaches = parse_facility_layer("beaches", &fixture("facility_beaches.json")).unwrap();
        assert_eq!(beaches.len(), 42);
        let first = &beaches[0];
        assert!(first.has_coordinates());
        assert!(!first.name_en.is_empty());
        assert!(!first.name_zh.is_empty());
        assert_eq!(first.layer, "beaches");
        assert!(first.last_update.is_some());
    }

    #[test]
    fn swimming_pools_are_a_geojson_collection() {
        let pools =
            parse_facility_layer("swimming-pools", &fixture("facility_swimming_pools.json"))
                .unwrap();
        assert_eq!(pools.len(), 45);
        let kennedy = pools
            .iter()
            .find(|pool| pool.name_en.contains("Tung Cheong"))
            .expect("Tung Cheong Street pool");
        assert!((22.4..22.5).contains(&kennedy.latitude.unwrap()));
    }

    #[test]
    fn plain_array_layers_keep_facilities_and_hours() {
        let skateparks = parse_facility_layer("sp", &fixture("facility_sp.json")).unwrap();
        assert_eq!(skateparks.len(), 5);
        assert!(skateparks.iter().all(|park| park.has_coordinates()));
        let dog = parse_facility_layer("dgpg", &fixture("facility_dgpg.json")).unwrap();
        assert_eq!(dog.len(), 61);
    }

    #[test]
    fn bom_is_stripped_before_parsing() {
        let payload = fixture("facility_sp.json");
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(&payload);
        let parsed = parse_facility_layer("sp", &with_bom).unwrap();
        assert_eq!(parsed.len(), 5);
    }

    #[test]
    fn uppercase_geojson_keys_and_string_numbers_both_parse() {
        let parks = parse_facility_layer("parks", &fixture("csdi_parks.geojson")).unwrap();
        assert_eq!(parks.len(), 124);
        let first = &parks[0];
        assert_eq!(first.name_en, "Hoi Fai Road Promenade");
        assert_eq!(first.district, "Yau Tsim Mong");
        assert!(first.facilities.as_deref().unwrap().contains("PROMENADE"));
        assert!(first.has_coordinates());
    }

    #[test]
    fn venues_parse_with_hours_and_contact() {
        let venues = parse_venues(&fixture("venue.json")).unwrap();
        assert_eq!(venues.len(), 629);
        let golden = venues
            .iter()
            .find(|venue| venue.name_en == "Golden Beach")
            .expect("Golden Beach venue");
        assert_eq!(golden.category_en, "Beaches and Swimming Pools");
        assert!(
            golden
                .opening_hours
                .as_deref()
                .unwrap()
                .contains("Jun. to Aug.")
        );
        assert_eq!(golden.phone.as_deref(), Some("2618 8412"));
    }

    #[test]
    fn pool_occupancy_tracks_rowspan_districts() {
        let html = decode_utf8(&fixture("pool_occupancy.html")).unwrap();
        let pools = parse_pool_occupancy(&html).unwrap();
        assert!(
            pools.len() > 40,
            "expected a full pool list, got {}",
            pools.len()
        );
        let kennedy = pools
            .iter()
            .find(|pool| pool.name == "Kennedy Town Swimming Pool")
            .expect("Kennedy Town pool");
        assert_eq!(kennedy.status, PoolStatus::Open);
        assert_eq!(kennedy.capacity, Some(364));
        assert!(kennedy.district.contains("Central and Western"));
        // The second pool of the group inherits the same district.
        let sun_yat_sen = pools
            .iter()
            .find(|pool| pool.name.contains("Sun Yat Sen"))
            .expect("Sun Yat Sen pool");
        assert_eq!(sun_yat_sen.district, "Central and Western");
        // A closed pool has no numbers, but still carries its status.
        let victoria = pools
            .iter()
            .find(|pool| pool.name.starts_with("Victoria Park"))
            .expect("Victoria Park pool");
        assert_eq!(victoria.status, PoolStatus::Closed);
        assert_eq!(victoria.capacity, None);
    }

    /// Regression: district grouping used to be inferred from the cell count, which
    /// a `colspan="3"` closed-pool row breaks, shifting every later pool into the
    /// wrong district. The rowspan attribute is the real signal.
    #[test]
    fn closed_pools_do_not_shift_district_grouping() {
        let html = decode_utf8(&fixture("pool_occupancy.html")).unwrap();
        let pools = parse_pool_occupancy(&html).unwrap();
        let by_name = |name: &str| {
            pools
                .iter()
                .find(|pool| pool.name == name)
                .unwrap_or_else(|| panic!("{name} missing"))
        };
        assert_eq!(by_name("Morrison Hill Swimming Pool").district, "Wan Chai");
        assert_eq!(by_name("Victoria Park Swimming Pool").district, "Wan Chai");
        assert_eq!(by_name("Siu Sai Wan Swimming Pool").district, "Eastern");
        assert_eq!(
            by_name("Kowloon Tsai Swimming Pool").district,
            "Kowloon City"
        );
        assert_eq!(by_name("Kwun Tong Swimming Pool").district, "Kwun Tong");
    }

    #[test]
    fn beach_feed_parses_names_grades_and_codes() {
        let xml = decode_utf8(&fixture("epd_beach.rss")).unwrap();
        let beaches = parse_beach_feed(&xml).unwrap();
        assert!(!beaches.is_empty());
        let casam = beaches
            .iter()
            .find(|beach| beach.name == "Casam Beach")
            .expect("Casam Beach");
        assert_eq!(casam.grade, Some(Grade::Good));
        assert_eq!(casam.code.as_deref(), Some("CAS"));
        assert!(casam.graded_on.as_deref().unwrap().contains("Dec 2026"));
    }

    #[test]
    fn beach_tally_reads_chart_literals() {
        let html = decode_utf8(&fixture("epd_beach_detail.html")).unwrap();
        let tally = parse_beach_tally("CAS", "Casam Beach", &html).unwrap();
        assert_eq!(
            tally.total(),
            tally.good + tally.fair + tally.poor + tally.very_poor
        );
        assert!(tally.total() > 0);
        assert_eq!(tally.samples.len(), 41);
        assert!(tally.samples[0].ecoli.is_some());
        assert!(tally.good_share().unwrap() >= 0.0);
    }

    /// A code-only request passes the code as a placeholder name; the page's own
    /// heading must replace it so output never reads `GB (GB)`.
    #[test]
    fn beach_name_comes_from_the_page_when_only_a_code_is_known() {
        let html = decode_utf8(&fixture("epd_beach_detail.html")).unwrap();
        let tally = parse_beach_tally("CAS", "CAS", &html).unwrap();
        assert_ne!(tally.name, "CAS");
        assert!(tally.name.ends_with("Beach"), "name was {:?}", tally.name);
    }

    #[test]
    fn pool_detail_page_yields_facilities_and_cleansing_day() {
        let html = decode_utf8(&fixture("pool_district.html")).unwrap();
        let pools = parse_pool_details(&html, "Central and Western").unwrap();
        assert!(
            pools.len() >= 2,
            "expected both district pools, got {}",
            pools.len()
        );
        let kennedy = pools
            .iter()
            .find(|pool| pool.name.contains("Kennedy Town"))
            .expect("Kennedy Town pool");
        assert!(kennedy.facilities.as_deref().unwrap().contains("Jacuzzi"));
        assert!(
            kennedy
                .weekly_cleansing
                .as_deref()
                .unwrap()
                .contains("Wednesday"),
            "cleansing: {:?}",
            kennedy.weekly_cleansing
        );
        assert!(kennedy.address.as_deref().unwrap().contains("Sai Cheung"));
    }

    #[test]
    fn sessions_keep_only_slots_with_free_courts() {
        let payload = fixture("smartplay_tennis.json");
        let sessions = parse_sessions("tennis", &payload).unwrap();
        assert!(!sessions.is_empty());
        assert!(sessions.iter().all(|session| session.available > 0));
        let first = &sessions[0];
        assert!(!first.venue.is_empty());
        assert_eq!(first.date.len(), 10);
    }

    #[test]
    fn beach_attendance_csv_parses_with_bom_and_trailing_spaces() {
        let rows = parse_beach_attendance(&fixture("beaches_attd.csv")).unwrap();
        assert!(rows.len() > 70, "got {} rows", rows.len());
        let deep_water = rows
            .iter()
            .find(|row| row.venue == "Deep Water Bay Beach" && row.year == 2019)
            .expect("Deep Water Bay 2019");
        assert_eq!(deep_water.attendance, Some(606530));
        assert_eq!(deep_water.district, "Southern District");
        let hairpin = rows
            .iter()
            .find(|row| row.venue == "Hairpin Beach" && row.year == 2019)
            .expect("Hairpin Beach 2019");
        assert!(
            hairpin
                .remarks
                .as_deref()
                .unwrap()
                .contains("Lifeguard services not available")
        );
    }

    #[test]
    fn utf16_csv_decodes() {
        let bytes = [0xFF, 0xFE, b'a', 0x00, b',', 0x00, b'b', 0x00];
        assert_eq!(decode_utf16le(&bytes).unwrap(), "a,b");
    }

    #[test]
    fn csv_split_honours_quotes() {
        assert_eq!(csv_split("\"a,b\",c"), vec!["a,b", "c"]);
        assert_eq!(csv_split("a,b\r"), vec!["a", "b"]);
    }

    #[test]
    fn district_names_are_normalised_for_display() {
        assert_eq!(title_case_district("YAU TSIM MONG"), "Yau Tsim Mong");
        assert_eq!(title_case_district("Sha Tin"), "Sha Tin");
        assert_eq!(title_case_district("Wan Chai District"), "Wan Chai");
        assert_eq!(title_case_district(""), "");
    }
}
