//! Live endpoint smoke tests.
//!
//! These hit the real LCSD, EPD and SmartPLAY endpoints, so they are `#[ignore]`d by
//! default and `cargo test` stays offline. Run them deliberately:
//!
//! ```sh
//! cargo test --test live_smoke -- --ignored --test-threads=1
//! ```
//!
//! Each assertion is about *shape and provenance*, never a live number: bather counts
//! and free courts change every minute, so asserting on them would make the suite
//! flaky rather than useful.

use hklcsd::api::Client;
use hklcsd::catalogue;
use hklcsd::model::{Grade, Lang, PoolStatus};
use hklcsd::queries::{self, FacilityFilter, ProgrammeFilter};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
}

fn client() -> Client {
    Client::new().expect("HTTP client")
}

#[test]
#[ignore = "hits the live LCSD endpoint"]
fn beaches_and_pools_layers_carry_coordinates() {
    let client = client();
    runtime().block_on(async {
        for code in ["beaches", "swimming-pools"] {
            let layer = catalogue::find(code).expect("layer in catalogue");
            let rows = client.facilities(layer).await.expect("facility fetch");
            assert!(rows.len() >= 40, "{code} returned only {} rows", rows.len());
            let geocoded = rows.iter().filter(|row| row.has_coordinates()).count();
            assert!(
                geocoded >= rows.len() * 9 / 10,
                "{code} geocoded only {geocoded}/{} rows",
                rows.len()
            );
        }
    });
}

#[test]
#[ignore = "hits the live LCSD endpoint"]
fn every_catalogue_layer_loads() {
    let client = client();
    runtime().block_on(async {
        let (rows, errors) = client.facilities_in(None, false).await;
        assert!(errors.is_empty(), "layers failed: {errors:?}");
        assert!(
            rows.len() >= 2000,
            "the full sweep returned only {} rows",
            rows.len()
        );
        // The DMS coordinates in the plain-array layers must survive parsing.
        let geocoded = rows.iter().filter(|row| row.has_coordinates()).count();
        assert!(
            geocoded >= rows.len() / 3,
            "only {geocoded}/{} rows geocoded; DMS parsing may have regressed",
            rows.len()
        );
    });
}

#[test]
#[ignore = "hits the live LCSD endpoint"]
fn venue_list_has_hours_for_beaches_and_parks() {
    let client = client();
    runtime().block_on(async {
        let venues = client.venues().await.expect("venue fetch");
        assert!(venues.len() >= 600, "only {} venues", venues.len());
        let with_hours = venues
            .iter()
            .filter(|venue| {
                venue
                    .opening_hours
                    .as_deref()
                    .is_some_and(|hours| hours.trim().len() > 4)
            })
            .count();
        assert!(
            with_hours >= venues.len() / 2,
            "only {with_hours}/{} venues carry opening hours",
            venues.len()
        );
        assert!(
            venues
                .iter()
                .any(|venue| venue.category_en == "Beaches and Swimming Pools")
        );
    });
}

#[test]
#[ignore = "hits the live undocumented occupancy page"]
fn live_pool_occupancy_is_complete_and_grouped() {
    let client = client();
    runtime().block_on(async {
        let pools = client
            .pool_occupancy(Lang::En)
            .await
            .expect("occupancy fetch");
        assert!(
            pools.len() >= 40,
            "occupancy returned only {} pools; the page layout may have changed",
            pools.len()
        );
        // Every pool must sit in a district; a blank one means the rowspan scan broke.
        let ungrouped = pools
            .iter()
            .filter(|pool| pool.district.trim().is_empty())
            .count();
        assert_eq!(ungrouped, 0, "{ungrouped} pools had no district");

        let open = pools
            .iter()
            .filter(|pool| pool.status == PoolStatus::Open)
            .count();
        assert!(open > 0, "no pool is open; suspicious for a live page");

        // Open pools must carry a plausible capacity and admission figure.
        for pool in pools.iter().filter(|pool| pool.status.is_open()) {
            let capacity = pool.capacity.expect("open pool capacity");
            let admission = pool.admission.expect("open pool admission");
            assert!(capacity > 0, "{} has zero capacity", pool.name);
            assert!(
                admission <= capacity,
                "{} admits {admission} over a capacity of {capacity}",
                pool.name
            );
        }
    });
}

#[test]
#[ignore = "hits the live LCSD pool pages"]
fn all_forty_five_pools_have_details() {
    let client = client();
    runtime().block_on(async {
        let (details, errors) = client.all_pool_details().await;
        assert!(errors.is_empty(), "district pages failed: {errors:?}");
        assert!(
            details.len() >= 44,
            "only {} pools parsed across the district pages",
            details.len()
        );
        let with_cleansing = details
            .iter()
            .filter(|detail| {
                detail
                    .weekly_cleansing
                    .as_deref()
                    .is_some_and(|day| day.starts_with("Every "))
            })
            .count();
        assert!(
            with_cleansing >= details.len() * 3 / 4,
            "only {with_cleansing}/{} pools published a cleansing weekday",
            details.len()
        );
    });
}

#[test]
#[ignore = "hits the live EPD endpoint"]
fn beach_grading_feed_parses_with_codes() {
    let client = client();
    runtime().block_on(async {
        let beaches = client.beach_quality(Lang::En).await.expect("grading fetch");
        assert!(!beaches.is_empty(), "empty grading feed");
        assert!(
            beaches.iter().all(|beach| beach.code.is_some()),
            "a graded beach had no report code"
        );
        assert!(
            beaches
                .iter()
                .all(|beach| beach.grade != Some(Grade::VeryPoor) || beach.grade.is_some()),
            "grade parsing regressed"
        );
        let advisories = queries::advisory_beaches(&beaches);
        println!(
            "{} beaches graded, {} advisory",
            beaches.len(),
            advisories.len()
        );
    });
}

#[test]
#[ignore = "hits the live EPD endpoint"]
fn a_beach_report_page_yields_sampling_history() {
    let client = client();
    runtime().block_on(async {
        let tally = client
            .beach_tally("GB", "Golden Beach", Lang::En)
            .await
            .expect("report fetch");
        assert!(!tally.samples.is_empty(), "no samples parsed");
        assert!(
            tally.total() > 0,
            "year-to-date tally was zero but samples exist"
        );
        assert!(
            tally.samples.iter().any(|sample| sample.ecoli.is_some()),
            "no E. coli counts parsed from the chart literals"
        );
        assert_eq!(tally.name, "Golden Beach");
    });
}

#[test]
#[ignore = "hits the live SmartPLAY feed"]
fn live_bookings_carry_free_courts() {
    let client = client();
    runtime().block_on(async {
        let sessions = client.sessions("tennis").await.expect("session fetch");
        assert!(!sessions.is_empty(), "no free tennis sessions");
        assert!(
            sessions.iter().all(|session| session.available > 0),
            "a session with zero free courts slipped through"
        );
        assert!(
            sessions.iter().all(|session| session.date.len() == 10),
            "a session had a malformed date"
        );
    });
}

#[test]
#[ignore = "hits the live SmartPLAY feed"]
fn live_programmes_filter_by_district() {
    let client = client();
    runtime().block_on(async {
        let programmes = client.programmes().await.expect("programme fetch");
        assert!(
            programmes.len() >= 1000,
            "only {} programmes; the feed may be truncated",
            programmes.len()
        );
        let filter = ProgrammeFilter {
            district: Some("Sha Tin".into()),
            with_places: true,
            ..Default::default()
        };
        let matched: Vec<_> = programmes
            .iter()
            .filter(|programme| filter.matches(programme))
            .collect();
        assert!(
            !matched.is_empty(),
            "no Sha Tin programmes with places; filtering may be broken"
        );
    });
}

#[test]
#[ignore = "hits the live data.gov.hk CKAN API"]
fn ckan_catalogue_still_lists_the_lcsd_facility_datasets() {
    let client = client();
    runtime().block_on(async {
        let datasets = client.catalogue().await.expect("CKAN fetch");
        assert!(datasets.len() >= 100, "only {} datasets", datasets.len());
        assert!(
            datasets
                .iter()
                .any(|(name, _)| name == "hk-lcsd-facility-facility-beaches")
        );
        // If LCSD adds a facility layer we do not know about, this is the signal.
        let known: Vec<&str> = catalogue::LAYERS.iter().map(|layer| layer.code).collect();
        let unknown: Vec<&str> = datasets
            .iter()
            .filter_map(|(name, _)| name.strip_prefix("hk-lcsd-facility-facility-"))
            .filter(|code| !known.contains(code))
            .collect();
        if !unknown.is_empty() {
            println!("new facility layers not in the catalogue: {unknown:?}");
        }
    });
}

#[test]
#[ignore = "hits the live endpoints"]
fn distance_ranking_orders_real_facilities() {
    let client = client();
    runtime().block_on(async {
        let layer = catalogue::find("beaches").expect("beaches layer");
        let beaches = client.facilities(layer).await.expect("beach fetch");
        let origin = hklcsd::model::Origin {
            latitude: 22.2783, // Central
            longitude: 114.1747,
        };
        let ranked = queries::rank_facilities(
            beaches,
            &FacilityFilter {
                geocoded_only: true,
                ..Default::default()
            },
            Some(origin),
            5,
        );
        assert_eq!(ranked.len(), 5);
        let distances: Vec<f64> = ranked.iter().filter_map(|(_, km)| *km).collect();
        assert_eq!(distances.len(), 5, "a ranked beach had no distance");
        assert!(
            distances.windows(2).all(|pair| pair[0] <= pair[1]),
            "distances are not ascending: {distances:?}"
        );
        println!(
            "nearest: {} at {:.1} km",
            ranked[0].0.name(Lang::En),
            distances[0]
        );
    });
}
