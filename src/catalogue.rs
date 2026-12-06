//! The facility-layer catalogue: codes, names, and where each layer lives.
//!
//! Codes come from LCSD's own open-data plan and the `data.gov.hk` CKAN API. The
//! list is pinned here so the CLI can answer `hklcsd layers` without a network call,
//! and so an unknown code fails loudly instead of fetching a 404 page.

use serde::{Deserialize, Serialize};

/// One published facility layer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Layer {
    /// Code used in the LCSD file name, e.g. `swimming-pools`.
    pub code: &'static str,
    /// Human name as published on data.gov.hk.
    pub title: &'static str,
    /// Broad grouping used for discovery output.
    pub group: Group,
    /// True when the payload is a GeoJSON `FeatureCollection`.
    pub geojson: bool,
    /// True when the payload starts with a UTF-8 BOM.
    pub bom: bool,
    /// True when rows are venues that carry their own coordinates.
    ///
    /// `fiteqmt` is the exception: it lists equipment per room and has no location
    /// of its own, so it is excluded from distance ranking and geocoded searches
    /// instead of polluting them with 1,925 ungeocoded rows.
    pub geocoded: bool,
}

/// Broad grouping of a facility layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Water,
    Parks,
    Sports,
    Community,
}

impl Group {
    /// Parse a group name as accepted on the command line.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "water" | "swim" | "aquatic" => Some(Self::Water),
            "parks" | "park" | "greenery" => Some(Self::Parks),
            "sports" | "sport" | "pitches" => Some(Self::Sports),
            "community" | "other" => Some(Self::Community),
            _ => None,
        }
    }

    /// Label used in listings.
    pub fn label(self) -> &'static str {
        match self {
            Self::Water => "water",
            Self::Parks => "parks",
            Self::Sports => "sports",
            Self::Community => "community",
        }
    }
}

macro_rules! layers {
    ($(($code:literal, $title:literal, $group:ident, $geojson:literal, $bom:literal, $geocoded:literal)),* $(,)?) => {
        /// Every facility layer known to this build.
        pub const LAYERS: &[Layer] = &[
            $(Layer {
                code: $code,
                title: $title,
                group: Group::$group,
                geojson: $geojson,
                bom: $bom,
                geocoded: $geocoded,
            }),*
        ];
    };
}

layers![
    ("beaches", "Beaches", Water, true, false, true),
    ("swimming-pools", "Swimming Pools", Water, true, false, true),
    ("wsc", "Water Sports Centres", Water, true, false, true),
    ("mbp", "Model Boat Pools", Water, false, false, true),
    ("parks", "Parks, Zoos and Gardens", Parks, true, false, true),
    ("bbqs", "Barbecue Sites", Parks, false, false, true),
    (
        "dgpg",
        "Dog Gardens / Pet Gardens",
        Parks,
        false,
        false,
        true
    ),
    ("ipfp", "Inclusive Park for Pets", Parks, true, false, true),
    (
        "pefac",
        "Play Equipment for All Children",
        Parks,
        false,
        false,
        true
    ),
    (
        "jtft",
        "Jogging Tracks and Fitness Trails",
        Parks,
        false,
        false,
        true
    ),
    ("fw", "Fitness Walking Tracks", Parks, false, true, true),
    (
        "ofe",
        "Outdoor Fitness Equipment",
        Parks,
        false,
        false,
        true
    ),
    ("cpr", "Children's Play Rooms", Parks, false, false, true),
    ("oat", "Open Air Theatres", Parks, false, false, true),
    ("mcpa", "Model Car Play Areas", Parks, false, false, true),
    ("rst", "Road Safety Towns", Parks, false, false, true),
    ("sc", "Sports Centres", Sports, false, false, true),
    ("sg", "Sports Grounds", Sports, false, false, true),
    ("tc", "Tennis Courts", Sports, false, false, true),
    ("tpc", "Tennis Practice Courts", Sports, false, false, true),
    (
        "bkbc",
        "Basketball Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "bmtc",
        "Badminton Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "vbc",
        "Volleyball Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "bvbc",
        "Beach Volleyball Courts",
        Sports,
        false,
        false,
        true
    ),
    (
        "hssp5",
        "5-a-side Hard-surface Soccer Pitches",
        Sports,
        false,
        false,
        true
    ),
    (
        "hssp7",
        "7-a-side Hard-surface Soccer Pitches",
        Sports,
        false,
        false,
        true
    ),
    (
        "sp11atp",
        "11-a-side Soccer Pitches (artificial turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "sp11ntp",
        "11-a-side Soccer Pitches (natural turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "sp7atp",
        "7-a-side Soccer Pitches (artificial turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "sp7ntp",
        "7-a-side Soccer Pitches (natural turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "hgatp",
        "Hockey Grounds (artificial turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "rpatp",
        "Rugby Pitches (artificial turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "rpntp",
        "Rugby Pitches (natural turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "cgatp",
        "Cricket Ground (artificial turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "cgf",
        "Cricket Ground (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "cgntp",
        "Cricket Ground (natural turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "nbc",
        "Netball Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "hbc",
        "Handball Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    (
        "gbc",
        "Gateball Courts (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    ("ar", "Archery Ranges", Sports, false, false, true),
    (
        "bbp",
        "Baseball Pitches (natural turf)",
        Sports,
        false,
        false,
        true
    ),
    (
        "rhc",
        "Roller Hockey Court (free outdoor)",
        Sports,
        false,
        false,
        true
    ),
    ("bg", "Bowling Greens", Sports, false, false, true),
    ("sp", "Skateparks", Sports, false, false, true),
    ("sbg", "Skateboard Grounds", Sports, false, false, true),
    ("rsr", "Roller Skating Rinks", Sports, false, false, true),
    (
        "ctg",
        "Cycling Tracks and Grounds",
        Sports,
        false,
        false,
        true
    ),
    (
        "scf",
        "Sports Climbing Facilities",
        Sports,
        false,
        false,
        true
    ),
    (
        "ottt",
        "Outdoor Table Tennis Tables",
        Sports,
        false,
        false,
        true
    ),
    ("fitrm", "Fitness Rooms", Sports, false, false, true),
    (
        "fiteqmt",
        "Fitness Room Equipment",
        Sports,
        false,
        false,
        false
    ),
    ("hc", "Holiday Camps", Community, true, false, true),
    (
        "ws",
        "Leisure Venues for Wedding Ceremonies",
        Community,
        false,
        true,
        true
    ),
];

/// Look up a layer by code, accepting the `facility-` prefix and case differences.
pub fn find(code: &str) -> Option<&'static Layer> {
    let normalised = code
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches("facility-")
        .to_string();
    LAYERS.iter().find(|layer| layer.code == normalised)
}

/// Every layer in a group, or all layers when no group is given.
pub fn in_group(group: Option<Group>) -> Vec<&'static Layer> {
    LAYERS
        .iter()
        .filter(|layer| group.is_none_or(|wanted| layer.group == wanted))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique() {
        let mut codes: Vec<&str> = LAYERS.iter().map(|layer| layer.code).collect();
        codes.sort_unstable();
        let before = codes.len();
        codes.dedup();
        assert_eq!(before, codes.len(), "duplicate layer code");
    }

    #[test]
    fn lookup_accepts_prefix_and_case() {
        assert!(find("beaches").is_some());
        assert!(find("Facility-Beaches").is_some());
        assert!(find("  swimming-pools ").is_some());
        assert!(find("not-a-layer").is_none());
    }

    #[test]
    fn water_group_covers_the_headline_datasets() {
        let water = in_group(Some(Group::Water));
        let codes: Vec<&str> = water.iter().map(|layer| layer.code).collect();
        assert!(codes.contains(&"beaches"));
        assert!(codes.contains(&"swimming-pools"));
    }

    #[test]
    fn geojson_layers_are_the_known_ones() {
        let geojson: Vec<&str> = LAYERS
            .iter()
            .filter(|layer| layer.geojson)
            .map(|layer| layer.code)
            .collect();
        assert_eq!(
            geojson,
            vec!["beaches", "swimming-pools", "wsc", "parks", "ipfp", "hc"]
        );
    }

    #[test]
    fn equipment_lists_are_the_only_ungeocoded_layers() {
        let ungeocoded: Vec<&str> = LAYERS
            .iter()
            .filter(|layer| !layer.geocoded)
            .map(|layer| layer.code)
            .collect();
        assert_eq!(ungeocoded, vec!["fiteqmt"]);
    }

    #[test]
    fn group_parses_from_cli_words() {
        assert_eq!(Group::parse("Water"), Some(Group::Water));
        assert_eq!(Group::parse("parks"), Some(Group::Parks));
        assert_eq!(Group::parse("nope"), None);
    }
}
