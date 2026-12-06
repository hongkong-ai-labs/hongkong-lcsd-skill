//! Typed records for every LCSD dataset this crate reads.

use serde::{Deserialize, Serialize};

/// One row of a facility layer, normalised across the three published dialects.
///
/// LCSD ships facility data as a plain array of `District_en/Name_cn/...` rows, as
/// a GeoJSON `FeatureCollection` with `NAME_EN` properties, or (for fitness
/// walking tracks and wedding venues) as `Title_en` rows. All three land here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Facility {
    /// Dataset code the row came from, e.g. `beaches` or `bbqs`.
    pub layer: String,
    pub name_en: String,
    pub name_zh: String,
    pub address_en: String,
    pub address_zh: String,
    pub district: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facilities: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancillary_facilities: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening_hours: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintenance_day: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courts: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geolocation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_update: Option<String>,
}

impl Facility {
    /// Display name in the requested language, falling back to the other one.
    pub fn name(&self, lang: Lang) -> &str {
        pick(lang, &self.name_en, &self.name_zh)
    }

    /// Address in the requested language, falling back to the other one.
    pub fn address(&self, lang: Lang) -> &str {
        pick(lang, &self.address_en, &self.address_zh)
    }

    /// True when the row carries usable coordinates.
    pub fn has_coordinates(&self) -> bool {
        matches!((self.latitude, self.longitude), (Some(lat), Some(lon))
            if lat != 0.0 && lon != 0.0)
    }

    /// Great-circle distance in kilometres, when both sides are geocoded.
    pub fn distance_km(&self, lat: f64, lon: f64) -> Option<f64> {
        Some(haversine_km(self.latitude?, self.longitude?, lat, lon))
    }
}

/// A geocoded search origin.
#[derive(Debug, Clone, Copy)]
pub struct Origin {
    pub latitude: f64,
    pub longitude: f64,
}

/// Great-circle distance between two WGS84 points, in kilometres.
pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0088;
    let (phi1, phi2) = (lat1.to_radians(), lat2.to_radians());
    let delta_phi = (lat2 - lat1).to_radians();
    let delta_lambda = (lon2 - lon1).to_radians();
    let a = (delta_phi / 2.0).sin().powi(2)
        + phi1.cos() * phi2.cos() * (delta_lambda / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * a.sqrt().asin()
}

/// One row of `venue.json`: a venue with contact details and opening hours but
/// no coordinates.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Venue {
    pub name_en: String,
    pub name_zh: String,
    pub category_en: String,
    pub category_zh: String,
    pub address_en: String,
    pub address_zh: String,
    pub district: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fax: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening_hours: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_holiday_hours: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
}

impl Venue {
    /// Display name in the requested language, falling back to the other one.
    pub fn name(&self, lang: Lang) -> &str {
        pick(lang, &self.name_en, &self.name_zh)
    }

    /// Category in the requested language, falling back to the other one.
    pub fn category(&self, lang: Lang) -> &str {
        pick(lang, &self.category_en, &self.category_zh)
    }
}

/// Live admission figures for one public swimming pool.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PoolOccupancy {
    pub district: String,
    pub name: String,
    pub status: PoolStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admission: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<u32>,
}

impl PoolOccupancy {
    /// Share of capacity currently in use, when the pool is open.
    pub fn utilisation(&self) -> Option<f64> {
        let capacity = self.capacity?;
        let admission = self.admission?;
        if capacity == 0 {
            return None;
        }
        Some(f64::from(admission) / f64::from(capacity) * 100.0)
    }
}

/// Pool opening status as published on the live occupancy page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolStatus {
    Open,
    Closed,
    /// Annual maintenance window (indoor or outdoor pools out of service).
    AnnualMaintenance,
    #[default]
    Unknown,
}

impl PoolStatus {
    /// Parse the published status cell.
    pub fn parse(raw: &str) -> Self {
        let value = raw.trim().to_ascii_lowercase();
        if value.starts_with("open") {
            Self::Open
        } else if value.contains("maintenance") {
            Self::AnnualMaintenance
        } else if value.starts_with("closed") || value.starts_with("suspend") {
            Self::Closed
        } else {
            Self::Unknown
        }
    }

    /// Short label used in tables and JSON output.
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::AnnualMaintenance => "maintenance",
            Self::Unknown => "unknown",
        }
    }

    /// True when the pool is admitting swimmers right now.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Open)
    }
}

/// Beach water-quality grade, best first so a worse grade compares greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Good,
    Fair,
    Poor,
    #[serde(rename = "very_poor")]
    VeryPoor,
}

impl Grade {
    /// Grade from the EPD's `Grade 1..4` numbering (1 = Good).
    pub fn from_number(number: u8) -> Option<Self> {
        match number {
            1 => Some(Self::Good),
            2 => Some(Self::Fair),
            3 => Some(Self::Poor),
            4 => Some(Self::VeryPoor),
            _ => None,
        }
    }

    /// Grade from a word such as `Good` or `Very Poor`.
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "good" | "grade 1" => Some(Self::Good),
            "fair" | "grade 2" => Some(Self::Fair),
            "poor" | "grade 3" => Some(Self::Poor),
            "very poor" | "grade 4" => Some(Self::VeryPoor),
            _ => None,
        }
    }

    /// The published wording.
    pub fn label(self) -> &'static str {
        match self {
            Self::Good => "Good",
            Self::Fair => "Fair",
            Self::Poor => "Poor",
            Self::VeryPoor => "Very Poor",
        }
    }

    /// True when EPD advises against swimming.
    pub fn is_advisory(self) -> bool {
        self >= Self::Poor
    }
}

/// One beach in the EPD grading feed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BeachQuality {
    pub name: String,
    pub grade: Option<Grade>,
    /// Report code used in EPD URLs, e.g. `CAS` for Casam Beach.
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graded_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_url: Option<String>,
}

/// One sampling result for a beach: grade plus the E. coli geometric mean.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeachSample {
    /// Sampling date as published, `MM-DD` for the current year.
    pub date: String,
    pub grade: Option<Grade>,
    /// E. coli counts per 100 ml (geometric mean of the five beach points).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecoli: Option<f64>,
}

/// Year-to-date grading tally for one beach.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BeachTally {
    pub code: String,
    pub name: String,
    pub good: u32,
    pub fair: u32,
    pub poor: u32,
    pub very_poor: u32,
    pub samples: Vec<BeachSample>,
}

impl BeachTally {
    /// Total samplings in the published window.
    pub fn total(&self) -> u32 {
        self.good + self.fair + self.poor + self.very_poor
    }

    /// Percentage of samplings rated Good, when any sampling exists.
    pub fn good_share(&self) -> Option<f64> {
        let total = self.total();
        if total == 0 {
            return None;
        }
        Some(f64::from(self.good) / f64::from(total) * 100.0)
    }

    /// The most recent sample, which is what the residency of a grade depends on.
    pub fn latest(&self) -> Option<&BeachSample> {
        self.samples.last()
    }
}

/// One bookable session: a court, pitch or pool slot with free places.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Session {
    /// SmartPLAY feed slug the session came from, e.g. `tennis`.
    pub sport: String,
    pub district: String,
    pub venue: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facility_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// Date the session falls on, `YYYY-MM-DD`.
    pub date: String,
    pub start: String,
    pub end: String,
    /// Number of courts/pitches still free in this slot.
    pub available: u32,
}

/// One enrolment-based recreation or sports programme from SmartPLAY.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Programme {
    pub activity_no: String,
    pub name_en: String,
    pub name_zh: String,
    pub activity_type_en: String,
    pub activity_type_zh: String,
    pub district_en: String,
    pub district_zh: String,
    pub venue_en: String,
    pub venue_zh: String,
    pub start_date: String,
    pub end_date: String,
    pub day_en: String,
    pub start_time: String,
    pub end_time: String,
    pub target_group_en: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_age: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_age: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fee: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub places_left: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enrol_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enrol_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enrol_end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Programme {
    /// Programme name in the requested language, falling back to the other one.
    pub fn name(&self, lang: Lang) -> &str {
        pick(lang, &self.name_en, &self.name_zh)
    }

    /// Venue name in the requested language, falling back to the other one.
    pub fn venue(&self, lang: Lang) -> &str {
        pick(lang, &self.venue_en, &self.venue_zh)
    }

    /// True when the published enrolment window has not yet closed.
    pub fn is_open_for_enrolment(&self, today: &str) -> bool {
        if self.places_left == Some(0) {
            return false;
        }
        match &self.enrol_end {
            Some(end) => end.as_str() >= today,
            None => self.enrol_method.as_deref() == Some("WALKIN"),
        }
    }
}

/// Detailed opening info for one pool, scraped from the LCSD pool page.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PoolDetail {
    pub name: String,
    pub district: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// Indoor and outdoor pool facilities with dimensions and depth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facilities: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub barrier_free: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winter_schedule: Option<String>,
    /// Weekday of the weekly cleansing, with the holiday reschedule in brackets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekly_cleansing: Option<String>,
}

/// One year of attendance for one beach, from the statistics CSV.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BeachAttendance {
    pub year: u16,
    pub district: String,
    pub venue: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendance: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
}

/// Output language for bilingual fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Zh,
}

impl Lang {
    /// Parse a language tag, accepting the LCSD's own `tc` code.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "en" | "eng" | "english" => Some(Self::En),
            "zh" | "tc" | "cht" | "cn" | "b5" | "zh-hk" | "zh-tw" => Some(Self::Zh),
            _ => None,
        }
    }
}

fn pick<'a>(lang: Lang, en: &'a str, zh: &'a str) -> &'a str {
    let (first, second) = match lang {
        Lang::En => (en, zh),
        Lang::Zh => (zh, en),
    };
    if first.trim().is_empty() {
        second
    } else {
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_matches_known_distance() {
        // Central Plaza to Victoria Park is roughly 2 km.
        let km = haversine_km(22.2803, 114.1734, 22.2828, 114.1890);
        assert!((1.5..2.6).contains(&km), "unexpected distance {km}");
    }

    #[test]
    fn grade_ordering_puts_good_first() {
        assert!(Grade::Good < Grade::Fair);
        assert!(Grade::VeryPoor > Grade::Poor);
        assert!(Grade::Poor.is_advisory());
        assert!(!Grade::Fair.is_advisory());
    }

    #[test]
    fn grade_parses_numbers_and_words() {
        assert_eq!(Grade::from_number(1), Some(Grade::Good));
        assert_eq!(Grade::from_number(4), Some(Grade::VeryPoor));
        assert_eq!(Grade::from_number(5), None);
        assert_eq!(Grade::parse("Very Poor"), Some(Grade::VeryPoor));
        assert_eq!(Grade::parse("nonsense"), None);
    }

    #[test]
    fn pool_status_parses_published_labels() {
        assert_eq!(PoolStatus::parse("Open"), PoolStatus::Open);
        assert_eq!(PoolStatus::parse("Closed"), PoolStatus::Closed);
        assert_eq!(
            PoolStatus::parse("Annual Maintenance"),
            PoolStatus::AnnualMaintenance
        );
        assert_eq!(PoolStatus::parse(""), PoolStatus::Unknown);
    }

    #[test]
    fn utilisation_needs_capacity() {
        let pool = PoolOccupancy {
            capacity: Some(200),
            admission: Some(50),
            ..Default::default()
        };
        assert_eq!(pool.utilisation(), Some(25.0));
        let zero = PoolOccupancy {
            capacity: Some(0),
            admission: Some(0),
            ..Default::default()
        };
        assert_eq!(zero.utilisation(), None);
    }

    #[test]
    fn language_falls_back_when_one_side_is_empty() {
        let facility = Facility {
            name_en: "Golden Beach".into(),
            name_zh: String::new(),
            ..Default::default()
        };
        assert_eq!(facility.name(Lang::Zh), "Golden Beach");
        assert_eq!(facility.name(Lang::En), "Golden Beach");
    }

    #[test]
    fn lang_accepts_lcsd_codes() {
        assert_eq!(Lang::parse("tc"), Some(Lang::Zh));
        assert_eq!(Lang::parse("EN"), Some(Lang::En));
        assert_eq!(Lang::parse("fr"), None);
    }
}
