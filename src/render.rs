//! Text rendering. Everything here returns a `String`, so the CLI and the MCP
//! server format output identically.

use crate::model::{
    BeachQuality, BeachTally, Facility, Lang, PoolDetail, PoolOccupancy, Programme, Session, Venue,
};

/// Render a facility list as one block per row.
pub fn facilities(items: &[(Facility, Option<f64>)], lang: Lang, limit: usize) -> String {
    if items.is_empty() {
        return "No matching facilities.".to_string();
    }
    let mut out = String::new();
    for (index, (facility, distance)) in items.iter().take(limit_or_all(limit)).enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!("{}. {}\n", index + 1, facility.name(lang)));
        out.push_str(&format!("   layer     {}\n", facility.layer));
        if !facility.district.is_empty() {
            out.push_str(&format!("   district  {}\n", facility.district));
        }
        if !facility.address(lang).is_empty() {
            out.push_str(&format!("   address   {}\n", facility.address(lang)));
        }
        if let Some(distance) = distance {
            out.push_str(&format!("   distance  {distance:.1} km\n"));
        }
        if facility.has_coordinates() {
            out.push_str(&format!(
                "   location  {:.5}, {:.5}\n",
                facility.latitude.unwrap_or_default(),
                facility.longitude.unwrap_or_default()
            ));
        }
        if let Some(phone) = &facility.phone {
            out.push_str(&format!("   phone     {phone}\n"));
        }
        if let Some(hours) = &facility.opening_hours {
            out.push_str(&format!("   hours     {}\n", one_line(hours)));
        }
        if let Some(facilities) = &facility.facilities {
            out.push_str(&format!("   facilities {}\n", one_line(facilities)));
        }
        if let Some(remarks) = &facility.remarks {
            out.push_str(&format!("   remarks   {}\n", one_line(remarks)));
        }
    }
    out
}

/// Render the venue list with hours and contact details.
pub fn venues(items: &[&Venue], lang: Lang, limit: usize) -> String {
    if items.is_empty() {
        return "No matching venues.".to_string();
    }
    let mut out = String::new();
    for (index, venue) in items.iter().take(limit_or_all(limit)).enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!("{}. {}\n", index + 1, venue.name(lang)));
        if !venue.category(lang).is_empty() {
            out.push_str(&format!("   category  {}\n", venue.category(lang)));
        }
        if !venue.district.is_empty() {
            out.push_str(&format!("   district  {}\n", venue.district));
        }
        if !venue.address_en.is_empty() {
            out.push_str(&format!("   address   {}\n", venue.address_en));
        }
        if let Some(phone) = &venue.phone {
            out.push_str(&format!("   phone     {phone}\n"));
        }
        if let Some(hours) = &venue.opening_hours {
            out.push_str(&format!("   hours     {}\n", one_line(hours)));
        }
        if let Some(url) = &venue.url {
            out.push_str(&format!("   url       {url}\n"));
        }
    }
    out
}

/// Render live pool occupancy as a table with a summary line.
pub fn pool_occupancy(pools: &[PoolOccupancy]) -> String {
    if pools.is_empty() {
        return "No pools matched.".to_string();
    }
    let open = pools.iter().filter(|pool| pool.status.is_open()).count();
    let mut out = String::new();
    out.push_str(&format!(
        "{} pools ({} open) — live as of the fetch\n\n",
        pools.len(),
        open
    ));
    out.push_str(&format!(
        "{:<44} {:<20} {:>4} {:>6} {:>7} {:>5}\n",
        "POOL", "DISTRICT", "CAP", "IN", "FREE", "USE%"
    ));
    for pool in pools {
        let use_share = pool
            .utilisation()
            .map(|share| format!("{share:.0}%"))
            .unwrap_or_else(|| pool.status.label().to_string());
        out.push_str(&format!(
            "{:<44} {:<20} {:>4} {:>6} {:>7} {:>5}\n",
            truncate(&pool.name, 44),
            truncate(&pool.district, 20),
            pool.capacity
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".into()),
            pool.admission
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".into()),
            pool.allowed
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".into()),
            use_share
        ));
    }
    out
}

/// Render one pool's details.
pub fn pool_detail(detail: &PoolDetail) -> String {
    let mut out = format!("{}\n", detail.name);
    out.push_str(&format!("   district  {}\n", detail.district));
    if let Some(address) = &detail.address {
        out.push_str(&format!("   address   {address}\n"));
    }
    if let Some(phone) = &detail.phone {
        out.push_str(&format!("   phone     {phone}\n"));
    }
    if let Some(cleansing) = &detail.weekly_cleansing {
        out.push_str(&format!("   cleansing {}\n", one_line(cleansing)));
    }
    if let Some(facilities) = &detail.facilities {
        out.push_str(&format!("   facilities {}\n", one_line(facilities)));
    }
    if let Some(barrier) = &detail.barrier_free {
        out.push_str(&format!("   access    {}\n", one_line(barrier)));
    }
    if let Some(schedule) = &detail.winter_schedule {
        out.push_str(&format!("   winter    {}\n", one_line(schedule)));
    }
    out
}

/// Render the EPD grading feed with an advisory section.
pub fn beach_quality(beaches: &[BeachQuality]) -> String {
    beach_quality_or(beaches, "No graded beaches in the EPD feed.")
}

/// Render the grading feed, using `empty` when nothing matched the caller's filter.
pub fn beach_quality_or(beaches: &[BeachQuality], empty: &str) -> String {
    if beaches.is_empty() {
        return empty.to_string();
    }
    let mut out = String::new();
    let advisories: Vec<&BeachQuality> = beaches
        .iter()
        .filter(|beach| beach.grade.is_some_and(crate::model::Grade::is_advisory))
        .collect();
    if !advisories.is_empty() {
        out.push_str("ADVISORY — EPD rates these Poor or worse:\n");
        for beach in advisories {
            out.push_str(&format!(
                "  ! {} — {}\n",
                beach.name,
                beach.grade.map(|grade| grade.label()).unwrap_or("unknown")
            ));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "{} beaches graded {}:\n\n",
        beaches.len(),
        beaches
            .first()
            .and_then(|beach| beach.graded_on.clone())
            .unwrap_or_else(|| "latest sample".into())
    ));
    out.push_str(&format!(
        "{:<38} {:<10} {}\n",
        "BEACH", "GRADE", "REPORT CODE"
    ));
    for beach in beaches {
        out.push_str(&format!(
            "{:<38} {:<10} {}\n",
            truncate(&beach.name, 38),
            beach.grade.map(|grade| grade.label()).unwrap_or("unknown"),
            beach.code.as_deref().unwrap_or("-")
        ));
    }
    out.push_str(
        "\nEPD publishes only beaches graded Fair or above plus advisories, so absence \
         from this list is not a closure notice.\n",
    );
    out
}

/// Render one beach's yearly sampling history.
pub fn beach_tally(tally: &BeachTally) -> String {
    let mut out = format!("{} ({})\n", tally.name, tally.code);
    out.push_str(&format!(
        "   samples   {} this year — {} good, {} fair, {} poor, {} very poor\n",
        tally.total(),
        tally.good,
        tally.fair,
        tally.poor,
        tally.very_poor
    ));
    if let Some(share) = tally.good_share() {
        out.push_str(&format!("   good rate {share:.0}%\n"));
    }
    if let Some(latest) = tally.latest() {
        out.push_str(&format!(
            "   latest    {} — {}{}\n",
            latest.date,
            latest
                .grade
                .map(|grade| grade.label().to_string())
                .unwrap_or_else(|| "ungraded".into()),
            latest
                .ecoli
                .map(|value| format!(", {value:.0} E. coli/100 ml"))
                .unwrap_or_default()
        ));
    }
    if !tally.samples.is_empty() {
        out.push_str("\n   dates and E. coli counts:\n");
        for sample in tally.samples.iter().rev().take(10) {
            out.push_str(&format!(
                "     {}  {:<10} {}\n",
                sample.date,
                sample.grade.map(|grade| grade.label()).unwrap_or("-"),
                sample
                    .ecoli
                    .map(|value| format!("{value:.0}"))
                    .unwrap_or_else(|| "-".into())
            ));
        }
    }
    out
}

/// Render live bookable sessions.
pub fn sessions(items: &[Session], limit: usize) -> String {
    if items.is_empty() {
        return "No free sessions in the published feed.".to_string();
    }
    let mut out = format!("{} free sessions\n\n", items.len());
    out.push_str(&format!(
        "{:<26} {:<12} {:<13} {:>4} {}\n",
        "VENUE", "DISTRICT", "DATE", "FREE", "SLOT"
    ));
    for session in items.iter().take(limit_or_all(limit)) {
        out.push_str(&format!(
            "{:<26} {:<12} {:<13} {:>4} {}–{}\n",
            truncate(&session.venue, 26),
            truncate(&session.district, 12),
            session.date,
            session.available,
            session.start,
            session.end
        ));
    }
    out
}

/// Render programme listings.
pub fn programmes(items: &[Programme], lang: Lang, limit: usize) -> String {
    if items.is_empty() {
        return "No matching programmes.".to_string();
    }
    let mut out = format!("{} programmes\n\n", items.len());
    for (index, programme) in items.iter().take(limit_or_all(limit)).enumerate() {
        out.push_str(&format!(
            "{}. {} [{}]\n",
            index + 1,
            programme.name(lang),
            programme.activity_no
        ));
        out.push_str(&format!(
            "   when      {} to {} ({})\n",
            programme.start_date, programme.end_date, programme.day_en
        ));
        out.push_str(&format!(
            "   time      {}–{}\n",
            programme.start_time, programme.end_time
        ));
        out.push_str(&format!(
            "   where     {} ({})\n",
            programme.venue(lang),
            programme.district_en
        ));
        let places = match (programme.places_left, programme.quota) {
            (Some(left), Some(quota)) => format!("{left}/{quota} places left"),
            (Some(left), None) => format!("{left} places left"),
            _ => "places unknown".to_string(),
        };
        out.push_str(&format!("   places    {places}\n"));
        let age = match (programme.min_age, programme.max_age) {
            (Some(min), Some(max)) => format!("ages {min}-{max}"),
            (Some(min), None) => format!("ages {min}+"),
            _ => String::new(),
        };
        if !age.is_empty() {
            out.push_str(&format!("   {age}\n"));
        }
        out.push_str(&format!(
            "   fee       {}\n",
            programme
                .fee
                .map(|fee| if fee == 0.0 {
                    "free".to_string()
                } else {
                    format!("HK${fee:.0}")
                })
                .unwrap_or_else(|| "unknown".into())
        ));
        if let Some(method) = &programme.enrol_method {
            let window = match (&programme.enrol_start, &programme.enrol_end) {
                (Some(start), Some(end)) => format!(" ({start} to {end})"),
                _ => String::new(),
            };
            out.push_str(&format!("   enrol     {method}{window}\n"));
        }
    }
    out
}

/// Render the layer catalogue.
pub fn layers(layers: &[&crate::catalogue::Layer]) -> String {
    let mut out = format!("{} facility layers\n\n", layers.len());
    out.push_str(&format!(
        "{:<18} {:<10} {:<38} {}\n",
        "CODE", "GROUP", "TITLE", "SHAPE"
    ));
    for layer in layers {
        out.push_str(&format!(
            "{:<18} {:<10} {:<38} {}{}\n",
            layer.code,
            layer.group.label(),
            truncate(layer.title, 38),
            if layer.geojson { "geojson" } else { "array" },
            if layer.bom { " +bom" } else { "" }
        ));
    }
    out
}

fn limit_or_all(limit: usize) -> usize {
    if limit == 0 { usize::MAX } else { limit }
}

/// Collapse multi-line published prose into one line.
fn one_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Truncate on a character boundary, adding an ellipsis.
fn truncate(raw: &str, width: usize) -> String {
    if raw.chars().count() <= width {
        return raw.to_string();
    }
    let mut out: String = raw.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Grade, PoolStatus};

    #[test]
    fn empty_lists_say_so() {
        assert_eq!(facilities(&[], Lang::En, 0), "No matching facilities.");
        assert_eq!(venues(&[], Lang::En, 0), "No matching venues.");
    }

    #[test]
    fn facility_block_carries_distance_when_known() {
        let facility = Facility {
            name_en: "Victoria Park".into(),
            district: "Wan Chai".into(),
            latitude: Some(22.28),
            longitude: Some(114.19),
            phone: Some("1234 5678".into()),
            ..Default::default()
        };
        let text = facilities(&[(facility, Some(1.25))], Lang::En, 0);
        assert!(text.contains("Victoria Park"));
        assert!(text.contains("1.2 km"));
        assert!(text.contains("1234 5678"));
    }

    #[test]
    fn pool_table_marks_closed_pools() {
        let pools = vec![
            PoolOccupancy {
                name: "Open Pool".into(),
                district: "Wan Chai".into(),
                status: PoolStatus::Open,
                capacity: Some(100),
                admission: Some(42),
                allowed: Some(58),
            },
            PoolOccupancy {
                name: "Shut Pool".into(),
                district: "Wan Chai".into(),
                status: PoolStatus::Closed,
                ..Default::default()
            },
        ];
        let text = pool_occupancy(&pools);
        assert!(text.contains("2 pools (1 open)"));
        assert!(text.contains("42%"));
        assert!(text.contains("closed"));
    }

    #[test]
    fn advisory_beaches_are_called_out() {
        let beaches = vec![
            BeachQuality {
                name: "Good Beach".into(),
                grade: Some(Grade::Good),
                code: Some("GOO".into()),
                graded_on: Some("Fri, 04 Dec 2026".into()),
                report_url: None,
            },
            BeachQuality {
                name: "Bad Beach".into(),
                grade: Some(Grade::Poor),
                code: Some("BAD".into()),
                graded_on: None,
                report_url: None,
            },
        ];
        let text = beach_quality(&beaches);
        assert!(text.contains("ADVISORY"));
        assert!(text.contains("Bad Beach — Poor"));
    }

    #[test]
    fn truncate_respects_characters() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("泳灘泳灘泳灘", 4), "泳灘泳…");
    }

    #[test]
    fn layer_table_lists_codes() {
        let layers = crate::catalogue::in_group(Some(crate::catalogue::Group::Water));
        let text = super::layers(&layers);
        assert!(text.contains("beaches"));
        assert!(text.contains("swimming-pools"));
    }
}
