//! Filtering and ranking, kept free of presentation so both front ends share it.

use crate::model::{
    Facility, Grade, Lang, Origin, PoolOccupancy, PoolStatus, Programme, Session, Venue,
};

/// Criteria applied to a facility sweep.
#[derive(Debug, Clone, Default)]
pub struct FacilityFilter {
    /// Substring match over the English and Chinese names and addresses.
    pub query: Option<String>,
    pub district: Option<String>,
    pub group: Option<crate::catalogue::Group>,
    pub layer: Option<String>,
    /// Only rows that carry coordinates.
    pub geocoded_only: bool,
    /// Only rows whose name or facilities mention this word (e.g. `shower`).
    pub has: Option<String>,
}

impl FacilityFilter {
    /// True when the row passes every set criterion.
    pub fn matches(&self, facility: &Facility) -> bool {
        if self.geocoded_only && !facility.has_coordinates() {
            return false;
        }
        if let Some(district) = &self.district
            && !contains_ignore_case(&facility.district, district)
        {
            return false;
        }
        if let Some(layer) = &self.layer
            && !facility.layer.eq_ignore_ascii_case(layer)
        {
            return false;
        }
        if let Some(word) = &self.has {
            let haystack = [
                facility.facilities.as_deref(),
                facility.ancillary_facilities.as_deref(),
                facility.remarks.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            if !contains_ignore_case(&haystack, word) {
                return false;
            }
        }
        if let Some(query) = &self.query {
            let hit = contains_ignore_case(&facility.name_en, query)
                || contains_ignore_case(&facility.name_zh, query)
                || contains_ignore_case(&facility.address_en, query)
                || contains_ignore_case(&facility.address_zh, query)
                || contains_ignore_case(&facility.district, query);
            if !hit {
                return false;
            }
        }
        true
    }
}

/// Apply a filter, then sort by distance when an origin is given.
///
/// Rows without coordinates sort last rather than being dropped, because a venue
/// whose geocode LCSD never published is still a real venue.
pub fn rank_facilities(
    facilities: Vec<Facility>,
    filter: &FacilityFilter,
    origin: Option<Origin>,
    limit: usize,
) -> Vec<(Facility, Option<f64>)> {
    let mut scored: Vec<(Facility, Option<f64>)> = facilities
        .into_iter()
        .filter(|facility| filter.matches(facility))
        .map(|facility| {
            let distance =
                origin.and_then(|origin| facility.distance_km(origin.latitude, origin.longitude));
            (facility, distance)
        })
        .collect();

    scored.sort_by(|left, right| match (left.1, right.1) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => left.0.name(Lang::En).cmp(right.0.name(Lang::En)),
    });

    if limit > 0 {
        scored.truncate(limit);
    }
    scored
}

/// Filter pools by name, district and open status.
pub fn filter_pools(
    pools: &[PoolOccupancy],
    query: Option<&str>,
    district: Option<&str>,
    only_open: bool,
) -> Vec<PoolOccupancy> {
    pools
        .iter()
        .filter(|pool| {
            if only_open && !pool.status.is_open() {
                return false;
            }
            if let Some(district) = district
                && !contains_ignore_case(&pool.district, district)
            {
                return false;
            }
            if let Some(query) = query
                && !contains_ignore_case(&pool.name, query)
                && !contains_ignore_case(&pool.district, query)
            {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

/// Filter sessions by sport, district, venue and date.
pub fn filter_sessions(
    sessions: &[Session],
    district: Option<&str>,
    date: Option<&str>,
    venue: Option<&str>,
) -> Vec<Session> {
    sessions
        .iter()
        .filter(|session| {
            if let Some(district) = district
                && !contains_ignore_case(&session.district, district)
            {
                return false;
            }
            if let Some(date) = date
                && session.date != date
            {
                return false;
            }
            if let Some(venue) = venue
                && !contains_ignore_case(&session.venue, venue)
            {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

/// Filter programmes by district, activity type, age and enrolment state.
#[derive(Debug, Clone, Default)]
pub struct ProgrammeFilter {
    pub district: Option<String>,
    pub activity_type: Option<String>,
    pub query: Option<String>,
    /// Only programmes whose enrolment window is open today (`YYYY-MM-DD`).
    pub enrolable: Option<String>,
    pub min_age: Option<u32>,
    /// Only programmes with places left.
    pub with_places: bool,
}

impl ProgrammeFilter {
    /// True when the programme passes every set criterion.
    pub fn matches(&self, programme: &Programme) -> bool {
        if self.with_places && programme.places_left == Some(0) {
            return false;
        }
        if let Some(district) = &self.district
            && !contains_ignore_case(&programme.district_en, district)
            && !contains_ignore_case(&programme.district_zh, district)
        {
            return false;
        }
        if let Some(kind) = &self.activity_type
            && !contains_ignore_case(&programme.activity_type_en, kind)
            && !contains_ignore_case(&programme.activity_type_zh, kind)
        {
            return false;
        }
        if let Some(query) = &self.query
            && !contains_ignore_case(&programme.name_en, query)
            && !contains_ignore_case(&programme.name_zh, query)
            && !contains_ignore_case(&programme.venue_en, query)
        {
            return false;
        }
        if let Some(age) = self.min_age {
            let too_young = programme.min_age.is_some_and(|minimum| minimum > age);
            let too_old = programme.max_age.is_some_and(|maximum| maximum < age);
            if too_young || too_old {
                return false;
            }
        }
        if let Some(today) = &self.enrolable
            && !programme.is_open_for_enrolment(today)
        {
            return false;
        }
        true
    }
}

/// Venues whose category or name matches, for the `venue` command.
pub fn filter_venues<'a>(
    venues: &'a [Venue],
    query: Option<&str>,
    category: Option<&str>,
    district: Option<&str>,
) -> Vec<&'a Venue> {
    venues
        .iter()
        .filter(|venue| {
            if let Some(category) = category
                && !contains_ignore_case(&venue.category_en, category)
                && !contains_ignore_case(&venue.category_zh, category)
            {
                return false;
            }
            if let Some(district) = district
                && !contains_ignore_case(&venue.district, district)
            {
                return false;
            }
            if let Some(query) = query
                && !contains_ignore_case(&venue.name_en, query)
                && !contains_ignore_case(&venue.name_zh, query)
                && !contains_ignore_case(&venue.address_en, query)
            {
                return false;
            }
            true
        })
        .collect()
}

/// Beaches that need care: graded Poor or worse in the current window.
pub fn advisory_beaches(
    beaches: &[crate::model::BeachQuality],
) -> Vec<&crate::model::BeachQuality> {
    beaches
        .iter()
        .filter(|beach| beach.grade.is_some_and(Grade::is_advisory))
        .collect()
}

/// Sort open pools by how full they are, quietest or busiest first.
///
/// Closed and maintenance pools carry no utilisation, so they sort last either way
/// and stay visible rather than being dropped.
pub fn sort_pools_by_utilisation(
    pools: Vec<PoolOccupancy>,
    busiest_first: bool,
) -> Vec<PoolOccupancy> {
    let mut scored: Vec<(PoolOccupancy, Option<f64>)> = pools
        .into_iter()
        .map(|pool| {
            let share = pool.utilisation();
            (pool, share)
        })
        .collect();
    scored.sort_by(|left, right| match (left.1, right.1) {
        (Some(a), Some(b)) => {
            if busiest_first {
                b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => left.0.name.cmp(&right.0.name),
    });
    scored.into_iter().map(|(pool, _)| pool).collect()
}

/// Pools at or above a share of capacity, most crowded first.
pub fn crowded_pools(pools: &[PoolOccupancy], threshold_percent: f64) -> Vec<PoolOccupancy> {
    let mut selected: Vec<PoolOccupancy> = pools
        .iter()
        .filter(|pool| pool.status == PoolStatus::Open)
        .filter(|pool| {
            pool.utilisation()
                .is_some_and(|share| share >= threshold_percent)
        })
        .cloned()
        .collect();
    selected.sort_by(|left, right| {
        right
            .utilisation()
            .partial_cmp(&left.utilisation())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    selected
}

/// Case-insensitive substring test that also survives extra whitespace.
pub fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.trim().is_empty() {
        return true;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&needle.trim().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Facility;

    fn facility(name: &str, district: &str, lat: Option<f64>) -> Facility {
        Facility {
            layer: "sp".into(),
            name_en: name.into(),
            district: district.into(),
            latitude: lat,
            longitude: lat,
            facilities: Some("Drinking fountain".into()),
            ..Default::default()
        }
    }

    #[test]
    fn filters_combine() {
        let rows = vec![
            facility("Alpha Park", "Yau Tsim Mong", Some(22.3)),
            facility("Beta Park", "Sha Tin", None),
            facility("Gamma Court", "Sha Tin", Some(22.4)),
        ];
        let filter = FacilityFilter {
            district: Some("sha tin".into()),
            ..Default::default()
        };
        let kept = rank_facilities(rows, &filter, None, 0);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn distance_orders_nearest_first_and_ungeocoded_last() {
        let rows = vec![
            facility("Far", "X", Some(22.5)),
            facility("Unknown", "X", None),
            facility("Near", "X", Some(22.30)),
        ];
        let origin = Origin {
            latitude: 22.28,
            longitude: 22.28,
        };
        let kept = rank_facilities(rows, &FacilityFilter::default(), Some(origin), 0);
        assert_eq!(kept[0].0.name_en, "Near");
        assert_eq!(kept[2].0.name_en, "Unknown");
        assert!(kept[0].1.unwrap() < kept[1].1.unwrap());
    }

    #[test]
    fn has_filter_matches_facility_text() {
        let rows = vec![facility("Alpha Park", "X", None)];
        let filter = FacilityFilter {
            has: Some("fountain".into()),
            ..Default::default()
        };
        assert_eq!(rank_facilities(rows.clone(), &filter, None, 0).len(), 1);
        let missing = FacilityFilter {
            has: Some("shark net".into()),
            ..Default::default()
        };
        assert_eq!(rank_facilities(rows, &missing, None, 0).len(), 0);
    }

    #[test]
    fn limit_zero_means_everything() {
        let rows: Vec<Facility> = (0..25)
            .map(|index| facility(&format!("Park {index}"), "X", None))
            .collect();
        assert_eq!(
            rank_facilities(rows.clone(), &FacilityFilter::default(), None, 0).len(),
            25
        );
        assert_eq!(
            rank_facilities(rows, &FacilityFilter::default(), None, 5).len(),
            5
        );
    }

    #[test]
    fn crowded_pools_ignore_closed_ones() {
        let pools = vec![
            PoolOccupancy {
                name: "Busy".into(),
                status: PoolStatus::Open,
                capacity: Some(100),
                admission: Some(95),
                ..Default::default()
            },
            PoolOccupancy {
                name: "Shut".into(),
                status: PoolStatus::Closed,
                capacity: Some(100),
                admission: Some(100),
                ..Default::default()
            },
            PoolOccupancy {
                name: "Quiet".into(),
                status: PoolStatus::Open,
                capacity: Some(100),
                admission: Some(5),
                ..Default::default()
            },
        ];
        let crowded = crowded_pools(&pools, 50.0);
        assert_eq!(crowded.len(), 1);
        assert_eq!(crowded[0].name, "Busy");
    }

    #[test]
    fn sorting_puts_quietest_first_and_closed_last() {
        let pools = vec![
            PoolOccupancy {
                name: "Busy".into(),
                status: PoolStatus::Open,
                capacity: Some(100),
                admission: Some(90),
                ..Default::default()
            },
            PoolOccupancy {
                name: "Shut".into(),
                status: PoolStatus::Closed,
                ..Default::default()
            },
            PoolOccupancy {
                name: "Quiet".into(),
                status: PoolStatus::Open,
                capacity: Some(100),
                admission: Some(5),
                ..Default::default()
            },
        ];
        let quietest = sort_pools_by_utilisation(pools.clone(), false);
        assert_eq!(quietest[0].name, "Quiet");
        assert_eq!(quietest[2].name, "Shut");

        let busiest = sort_pools_by_utilisation(pools, true);
        assert_eq!(busiest[0].name, "Busy");
        assert_eq!(busiest[2].name, "Shut");
    }

    #[test]
    fn contains_ignore_case_trims_the_needle() {
        assert!(contains_ignore_case("Sha Tin", " sha tin "));
        assert!(!contains_ignore_case("Sha Tin", "Tuen Mun"));
        assert!(contains_ignore_case("anything", ""));
    }
}
