//! The only module that touches the network.
//!
//! Every URL pattern is documented in `notes/PROTOCOL.md`; nothing here guesses.
//! The client sends a browser-like `User-Agent` because LCSD's own pages sit behind
//! a WAF that refuses bare `reqwest` requests, and it never caches across calls: the
//! occupancy and booking data are live.

use anyhow::{Context, Result, bail};
use reqwest::Client as HttpClient;
use serde_json::Value;
use std::time::Duration;

use crate::catalogue::Layer;
use crate::model::{
    BeachAttendance, BeachQuality, BeachTally, Facility, Lang, PoolDetail, PoolOccupancy,
    Programme, Session, Venue,
};
use crate::parse;

/// Base for per-layer facility files.
pub const FACILITY_BASE: &str = "https://www.lcsd.gov.hk/datagovhk/facility";
/// The single venue list with contact details and hours.
pub const VENUE_URL: &str = "https://www.lcsd.gov.hk/datagovhk/venue/venue.json";
/// Beach attendance statistics CSV.
pub const BEACH_ATTENDANCE_URL: &str =
    "https://www.lcsd.gov.hk/datagovhk/stats/lcsd_beaches_attd.csv";
/// Pool attendance statistics CSV.
pub const POOL_ATTENDANCE_URL: &str =
    "https://www.lcsd.gov.hk/datagovhk/stats/lcsd_swimming_pool_attd.csv";
/// EPD beach grading feed, by language.
pub const BEACH_FEED_BASE: &str = "https://cd.epic.epd.gov.hk/beachpsi";
/// Undocumented but stable live pool occupancy table.
pub const POOL_OCCUPANCY_BASE: &str = "https://lcsd-swimming.xports.cn/swimming-pool-page";
/// Pool details, by district (`loc1` … `loc18`).
pub const POOL_DISTRICT_BASE: &str = "https://www.lcsd.gov.hk/clpss/en/webApp/Swimming.do";
/// SmartPLAY live availability, by sport slug.
pub const SMARTPLAY_BASE: &str =
    "https://data.smartplay.lcsd.gov.hk/rest/cms/api/v1/publ/contents/open-data";
/// CSDI file API for the parks layer (better attributes than the facility file).
pub const CSDI_PARKS_URL: &str = "https://portal.csdi.gov.hk/csdi-webpage/file-api?dataset_id=lcsd_rcd_1629267205215_19292&format=geojson&layer_name=PARKS";
/// data.gov.hk CKAN API, used to enumerate the catalogue instead of scraping HTML.
pub const CKAN_SEARCH: &str = "https://data.gov.hk/en-data/api/3/action/package_search";

/// Sports with a verified SmartPLAY availability feed.
pub const SPORTS: &[&str] = &["tennis", "badminton", "basketball", "volleyball"];

const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/126.0 Safari/537.36 hklcsd-skill";

/// A configured LCSD HTTP client.
#[derive(Debug, Clone)]
pub struct Client {
    http: HttpClient,
}

impl Client {
    /// Build a client with a browser-like user agent and a 30 second timeout.
    ///
    /// Two relaxations are deliberate: the live pool-occupancy host replies with
    /// obsolete folded (multi-line) and otherwise non-conforming headers, which
    /// hyper rejects by default, and LCSD's own pages refuse a bare `reqwest`
    /// user agent at the WAF. Without both, `pools` fails with "invalid HTTP
    /// header parsed".
    pub fn new() -> Result<Self> {
        let http = HttpClient::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .gzip(true)
            .http1_allow_obsolete_multiline_headers_in_responses(true)
            .http1_ignore_invalid_headers_in_responses(true)
            .build()
            .context("building the HTTP client")?;
        Ok(Self { http })
    }

    async fn get(&self, url: &str) -> Result<Vec<u8>> {
        let response = self
            .http
            .get(url)
            .send()
            .await
            .with_context(|| format!("requesting {url}"))?;
        let status = response.status();
        if !status.is_success() {
            bail!("{url} returned HTTP {status}");
        }
        Ok(response
            .bytes()
            .await
            .with_context(|| format!("reading the body of {url}"))?
            .to_vec())
    }

    async fn get_text(&self, url: &str) -> Result<String> {
        let bytes = self.get(url).await?;
        parse::decode_utf8(&bytes)
    }

    /// Fetch and parse one facility layer.
    pub async fn facilities(&self, layer: &Layer) -> Result<Vec<Facility>> {
        if layer.code == "parks" {
            // Parks are richer on CSDI; the facility file does not exist for them.
            return self.parks().await;
        }
        let url = format!("{FACILITY_BASE}/facility-{}.json", layer.code);
        let bytes = self.get(&url).await?;
        parse::parse_facility_layer(layer.code, &bytes)
    }

    /// Fetch parks, zoos and gardens from the CSDI file API (124 geocoded rows).
    pub async fn parks(&self) -> Result<Vec<Facility>> {
        let bytes = self.get(CSDI_PARKS_URL).await?;
        parse::parse_facility_layer("parks", &bytes)
    }

    /// Fetch every facility layer in a group, or all of them.
    ///
    /// A failing layer does not abort the sweep; its error is reported alongside the
    /// rows that did load.
    /// `geocoded_only` skips layers whose rows are not venues with a location of
    /// their own, such as the per-room fitness equipment list.
    pub async fn facilities_in(
        &self,
        group: Option<crate::catalogue::Group>,
        geocoded_only: bool,
    ) -> (Vec<Facility>, Vec<(String, String)>) {
        let layers: Vec<&crate::catalogue::Layer> = crate::catalogue::in_group(group)
            .into_iter()
            .filter(|layer| !geocoded_only || layer.geocoded)
            .collect();
        let mut rows = Vec::new();
        let mut errors = Vec::new();
        for layer in layers {
            match self.facilities(layer).await {
                Ok(mut facilities) => rows.append(&mut facilities),
                Err(error) => errors.push((layer.code.to_string(), format!("{error:#}"))),
            }
        }
        (rows, errors)
    }

    /// The venue list: 629 venues with hours, phone, fax, email and page URL.
    pub async fn venues(&self) -> Result<Vec<Venue>> {
        let bytes = self.get(VENUE_URL).await?;
        parse::parse_venues(&bytes)
    }

    /// Live pool occupancy, newest fetch every call.
    pub async fn pool_occupancy(&self, lang: Lang) -> Result<Vec<PoolOccupancy>> {
        let code = match lang {
            Lang::En => "en",
            Lang::Zh => "tc",
        };
        let html = self
            .get_text(&format!("{POOL_OCCUPANCY_BASE}?language={code}"))
            .await?;
        parse::parse_pool_occupancy(&html)
    }

    /// Pool details for one district page (`loc1` … `loc18`).
    pub async fn pool_details(
        &self,
        district_slug: &str,
        district_name: &str,
    ) -> Result<Vec<PoolDetail>> {
        let html = self
            .get_text(&format!("{POOL_DISTRICT_BASE}?dist={district_slug}"))
            .await?;
        parse::parse_pool_details(&html, district_name)
    }

    /// Pool details for every district page.
    pub async fn all_pool_details(&self) -> (Vec<PoolDetail>, Vec<(String, String)>) {
        let mut rows = Vec::new();
        let mut errors = Vec::new();
        for (slug, name) in DISTRICT_SLUGS {
            match self.pool_details(slug, name).await {
                Ok(mut details) => rows.append(&mut details),
                Err(error) => errors.push(((*slug).to_string(), format!("{error:#}"))),
            }
        }
        (rows, errors)
    }

    /// Beach water-quality grading from EPD.
    pub async fn beach_quality(&self, lang: Lang) -> Result<Vec<BeachQuality>> {
        let code = match lang {
            Lang::En => "en",
            Lang::Zh => "tc",
        };
        let xml = self
            .get_text(&format!("{BEACH_FEED_BASE}/{code}/beach2.rss"))
            .await?;
        parse::parse_beach_feed(&xml)
    }

    /// One beach's sampling history and year-to-date tally.
    pub async fn beach_tally(&self, code: &str, name: &str, lang: Lang) -> Result<BeachTally> {
        let language = match lang {
            Lang::En => "en",
            Lang::Zh => "tc",
        };
        let html = self
            .get_text(&format!(
                "https://cd.epic.epd.gov.hk/EPICDI/beach/gradingreport/{code}/?lang={language}"
            ))
            .await?;
        parse::parse_beach_tally(code, name, &html)
    }

    /// Live bookable sessions for one sport.
    pub async fn sessions(&self, sport: &str) -> Result<Vec<Session>> {
        let slug = sport.trim().to_ascii_lowercase();
        if !SPORTS.contains(&slug.as_str()) {
            bail!(
                "unknown sport `{sport}`; published feeds are: {}",
                SPORTS.join(", ")
            );
        }
        let bytes = self.get(&format!("{SMARTPLAY_BASE}/{slug}/file")).await?;
        parse::parse_sessions(&slug, &bytes)
    }

    /// The SmartPLAY programme feed, filtered by nothing (callers filter).
    pub async fn programmes(&self) -> Result<Vec<Programme>> {
        let bytes = self
            .get(&format!("{SMARTPLAY_BASE}/activity-prog/file"))
            .await?;
        parse::parse_programmes(&bytes)
    }

    /// Beach attendance statistics CSV.
    pub async fn beach_attendance(&self) -> Result<Vec<BeachAttendance>> {
        let bytes = self.get(BEACH_ATTENDANCE_URL).await?;
        parse::parse_beach_attendance(&bytes)
    }

    /// The published LCSD dataset catalogue straight from the CKAN API.
    ///
    /// Returns `(dataset name, title)` pairs so a caller can prove which layers a new
    /// LCSD release added.
    pub async fn catalogue(&self) -> Result<Vec<(String, String)>> {
        let url = format!("{CKAN_SEARCH}?q=organization:hk-lcsd&rows=200");
        let body = self.get_text(&url).await?;
        let value: Value = serde_json::from_str(&body).context("parsing the CKAN response")?;
        let results = value
            .get("result")
            .and_then(|result| result.get("results"))
            .and_then(Value::as_array)
            .context("CKAN response has no result.results array")?;
        Ok(results
            .iter()
            .filter_map(|dataset| {
                let name = dataset.get("name")?.as_str()?.to_string();
                let title = dataset
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                Some((name, title))
            })
            .collect())
    }
}

/// District page slugs, verified against links on the LCSD pool index page.
pub const DISTRICT_SLUGS: &[(&str, &str)] = &[
    ("loc1", "Eastern"),
    ("loc2", "Wan Chai"),
    ("loc3", "Central and Western"),
    ("loc4", "Southern"),
    ("loc5", "Yau Tsim Mong"),
    ("loc6", "Sham Shui Po"),
    ("loc7", "Kowloon City"),
    ("loc8", "Wong Tai Sin"),
    ("loc9", "Kwun Tong"),
    ("loc10", "Sha Tin"),
    ("loc11", "Sai Kung"),
    ("loc12", "Tuen Mun"),
    ("loc13", "Kwai Tsing"),
    ("loc14", "Yuen Long"),
    ("loc15", "North"),
    ("loc16", "Tai Po"),
    ("loc17", "Tsuen Wan"),
    ("loc18", "Islands"),
];

/// Resolve a district name to its pool-page slug.
pub fn district_slug(name: &str) -> Option<&'static str> {
    let wanted = name.trim().to_ascii_lowercase();
    DISTRICT_SLUGS
        .iter()
        .find(|(_, district)| district.to_ascii_lowercase() == wanted)
        .map(|(slug, _)| *slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_published_sport_has_a_slug() {
        assert!(SPORTS.contains(&"tennis"));
        assert!(SPORTS.contains(&"volleyball"));
    }

    #[test]
    fn district_lookup_is_case_insensitive() {
        assert_eq!(district_slug("central and western"), Some("loc3"));
        assert_eq!(district_slug("Sha Tin"), Some("loc10"));
        assert_eq!(district_slug("Atlantis"), None);
    }

    #[test]
    fn ungeocoded_layers_are_selectable_but_skippable() {
        let all = crate::catalogue::in_group(None);
        assert!(all.iter().any(|layer| layer.code == "fiteqmt"));
        let geocoded: Vec<&str> = all
            .iter()
            .filter(|layer| layer.geocoded)
            .map(|layer| layer.code)
            .collect();
        assert!(!geocoded.contains(&"fiteqmt"));
        assert!(geocoded.contains(&"beaches"));
    }

    #[test]
    fn district_slugs_are_unique() {
        let mut slugs: Vec<&str> = DISTRICT_SLUGS.iter().map(|(slug, _)| *slug).collect();
        slugs.sort_unstable();
        let before = slugs.len();
        slugs.dedup();
        assert_eq!(before, slugs.len());
    }
}
