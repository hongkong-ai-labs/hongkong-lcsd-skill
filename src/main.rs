//! `hklcsd` — Hong Kong LCSD beaches, pools, parks and leisure facilities.

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;

use hklcsd::api::{self, Client};
use hklcsd::catalogue::{self, Group};
use hklcsd::model::{Lang, Origin};
use hklcsd::queries::{self, FacilityFilter, ProgrammeFilter};
use hklcsd::render;

#[derive(Debug, Parser)]
#[command(
    name = "hklcsd",
    version,
    about = "Hong Kong LCSD beaches, pools, parks and leisure facilities",
    long_about = "Search LCSD facilities, live swimming-pool occupancy, EPD beach water \
                  quality and SmartPLAY bookings. No API key needed; every command reads \
                  the official LCSD, EPD and data.gov.hk endpoints."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List the facility layers this build knows about.
    Layers {
        /// Restrict to one group.
        #[arg(long, value_parser = parse_group)]
        group: Option<Group>,
    },
    /// Search facilities: beaches, pools, parks, pitches, barbecue sites and more.
    Facilities {
        /// Free text matched against names, addresses and district.
        query: Option<String>,
        /// District substring, e.g. "Sha Tin".
        #[arg(long)]
        district: Option<String>,
        /// Broad grouping.
        #[arg(long, value_parser = parse_group)]
        group: Option<Group>,
        /// One layer code, e.g. beaches, bbqs, tc.
        #[arg(long)]
        layer: Option<String>,
        /// Only rows whose facilities mention this word.
        #[arg(long)]
        has: Option<String>,
        /// Only rows with coordinates.
        #[arg(long)]
        geocoded: bool,
        /// Latitude to rank by distance.
        #[arg(long, requires = "lon")]
        lat: Option<f64>,
        /// Longitude to rank by distance.
        #[arg(long, requires = "lat")]
        lon: Option<f64>,
        /// Maximum rows; 0 means all.
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Output language.
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
        /// Emit JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Venues with official opening hours and contact details.
    Venues {
        query: Option<String>,
        /// Category substring, e.g. "Major Parks".
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        district: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
        #[arg(long)]
        json: bool,
    },
    /// Live swimming-pool admission figures.
    Pools {
        query: Option<String>,
        #[arg(long)]
        district: Option<String>,
        /// Only pools admitting swimmers now.
        #[arg(long)]
        open: bool,
        /// Minimum percent of capacity in use.
        #[arg(long)]
        min_use: Option<f64>,
        /// Order by how full the pool is.
        #[arg(long, value_parser = ["quietest", "busiest"])]
        sort: Option<String>,
        /// Maximum rows; 0 means all.
        #[arg(long, default_value_t = 0)]
        limit: usize,
        /// Emit JSON instead of text.
        #[arg(long)]
        json: bool,
        /// Output language.
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
    },
    /// Pool facilities, sessions and the weekly cleansing weekday.
    PoolDetail {
        query: Option<String>,
        /// Limit the fetch to one district page.
        #[arg(long)]
        district: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// EPD beach water quality grading.
    Beaches {
        query: Option<String>,
        /// Only beaches graded Poor or worse.
        #[arg(long)]
        advisory: bool,
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
        #[arg(long)]
        json: bool,
    },
    /// One beach's sampling history for the current year.
    BeachHistory {
        /// Beach name or EPD report code.
        beach: String,
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
        #[arg(long)]
        json: bool,
    },
    /// Live free booking slots from SmartPLAY.
    Bookings {
        /// Sport feed.
        #[arg(default_value = "tennis", value_parser = parse_sport)]
        sport: String,
        #[arg(long)]
        district: Option<String>,
        #[arg(long)]
        venue: Option<String>,
        /// Exact date, YYYY-MM-DD.
        #[arg(long)]
        date: Option<String>,
        #[arg(long, default_value_t = 40)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Community recreation and sports programmes.
    Programmes {
        query: Option<String>,
        #[arg(long)]
        district: Option<String>,
        #[arg(long)]
        activity_type: Option<String>,
        /// Only programmes open to this age.
        #[arg(long)]
        age: Option<u32>,
        /// Only programmes with places left.
        #[arg(long)]
        places: bool,
        /// Only programmes whose enrolment window is open today.
        #[arg(long)]
        enrolment: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long, value_parser = parse_lang, default_value = "en")]
        lang: Lang,
        #[arg(long)]
        json: bool,
    },
    /// Yearly beach attendance statistics.
    Attendance {
        beach: Option<String>,
        #[arg(long)]
        year: Option<u16>,
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Print which LCSD datasets data.gov.hk currently publishes.
    Catalogue {
        /// Only names that contain this substring.
        #[arg(long)]
        contains: Option<String>,
    },
    /// Run the MCP server.
    Mcp {
        /// Serve streamable HTTP on this address instead of stdio.
        #[arg(long)]
        bind: Option<String>,
        /// Require this bearer token on HTTP requests.
        #[arg(long, env = "HK_LCSD_MCP_TOKEN")]
        token: Option<String>,
    },
    /// Print a shell completion script.
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Print the manual page.
    Man,
}

/// Resolve a beach argument to an EPD report code and name.
///
/// Accepts either a feed name (`Repulse Bay`) or a report code (`GB`), because the
/// report pages are addressable by code and the feed only lists part of the beach
/// set — a code lets a caller reach a beach the current feed omits.
fn resolve_beach(
    beaches: &[hklcsd::model::BeachQuality],
    argument: &str,
) -> Result<(String, String)> {
    let looks_like_code = !argument.is_empty()
        && argument.chars().count() <= 4
        && argument
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit());
    if looks_like_code {
        // The report page is fetched by code, so the name is only a label.
        let name = beaches
            .iter()
            .find(|beach| beach.code.as_deref() == Some(argument))
            .map(|beach| beach.name.clone())
            .unwrap_or_else(|| argument.to_string());
        return Ok((argument.to_string(), name));
    }
    let matched = beaches
        .iter()
        .find(|candidate| queries::contains_ignore_case(&candidate.name, argument))
        .with_context(|| {
            format!(
                "no graded beach matches `{argument}`; pass an EPD code (e.g. GB, REP) to \
                 reach a beach the current feed omits"
            )
        })?;
    let code = matched
        .code
        .clone()
        .with_context(|| format!("{} has no EPD report code", matched.name))?;
    Ok((code, matched.name.clone()))
}

fn parse_group(raw: &str) -> Result<Group, String> {
    Group::parse(raw)
        .ok_or_else(|| format!("unknown group `{raw}`: water, parks, sports, community"))
}

fn parse_lang(raw: &str) -> Result<Lang, String> {
    Lang::parse(raw).ok_or_else(|| format!("unknown language `{raw}`: en or zh"))
}

fn parse_sport(raw: &str) -> Result<String, String> {
    let slug = raw.trim().to_ascii_lowercase();
    if api::SPORTS.contains(&slug.as_str()) {
        Ok(slug)
    } else {
        Err(format!("unknown sport `{raw}`: {}", api::SPORTS.join(", ")))
    }
}

fn main() -> Result<()> {
    // The runtime is built here, at the top level, and only for the commands that
    // need it. `mcp` builds its own: constructing one inside an async context makes
    // the server panic with "Cannot start a runtime from within a runtime".
    let cli = Cli::parse();

    // Commands that need no network are answered before any client is built.
    match &cli.command {
        Command::Layers { group } => {
            print!("{}", render::layers(&catalogue::in_group(*group)));
            return Ok(());
        }
        Command::Completions { shell } => {
            let mut command = Cli::command();
            let name = command.get_name().to_string();
            clap_complete::generate(*shell, &mut command, name, &mut std::io::stdout());
            return Ok(());
        }
        Command::Man => {
            let command = Cli::command();
            clap_mangen::Man::new(command).render(&mut std::io::stdout())?;
            return Ok(());
        }
        Command::Mcp { bind, token } => {
            let client = Client::new()?;
            return match bind {
                Some(address) => tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()?
                    .block_on(hklcsd::mcp::serve_http(client, address, token.clone())),
                None => hklcsd::mcp::serve_blocking(client),
            };
        }
        _ => {}
    }

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(dispatch(cli.command))
}

async fn dispatch(command: Command) -> Result<()> {
    let client = Client::new()?;
    match command {
        Command::Facilities {
            query,
            district,
            group,
            layer,
            has,
            geocoded,
            lat,
            lon,
            limit,
            lang,
            json,
        } => {
            let filter = FacilityFilter {
                query,
                district,
                group,
                layer: layer.clone(),
                geocoded_only: geocoded,
                has,
            };
            let facilities = match &layer {
                Some(code) => {
                    let layer = catalogue::find(code)
                        .with_context(|| format!("unknown layer `{code}`; run `hklcsd layers`"))?;
                    client.facilities(layer).await?
                }
                None => {
                    let (rows, errors) = client.facilities_in(group, geocoded).await;
                    for (layer, error) in &errors {
                        eprintln!("warning: layer {layer} failed: {error}");
                    }
                    rows
                }
            };
            let origin = match (lat, lon) {
                (Some(latitude), Some(longitude)) => Some(Origin {
                    latitude,
                    longitude,
                }),
                _ => None,
            };
            let ranked = queries::rank_facilities(facilities, &filter, origin, limit);
            if json {
                let payload: Vec<serde_json::Value> = ranked
                    .iter()
                    .map(|(facility, distance)| {
                        let mut value = serde_json::to_value(facility).unwrap_or_default();
                        if let Some(distance) = distance {
                            value["distance_km"] = serde_json::json!(distance);
                        }
                        value
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!("{}", render::facilities(&ranked, lang, 0));
            }
        }
        Command::Venues {
            query,
            category,
            district,
            limit,
            lang,
            json,
        } => {
            let venues = client.venues().await?;
            let selected = queries::filter_venues(
                &venues,
                query.as_deref(),
                category.as_deref(),
                district.as_deref(),
            );
            if json {
                let payload: Vec<&hklcsd::model::Venue> = selected
                    .iter()
                    .take(if limit == 0 { usize::MAX } else { limit })
                    .copied()
                    .collect();
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!("{}", render::venues(&selected, lang, limit));
            }
        }
        Command::Pools {
            query,
            district,
            open,
            min_use,
            sort,
            limit,
            json,
            lang,
        } => {
            let pools = client.pool_occupancy(lang).await?;
            let selected =
                queries::filter_pools(&pools, query.as_deref(), district.as_deref(), open);
            let selected = match min_use {
                Some(threshold) => queries::crowded_pools(&selected, threshold),
                None => selected,
            };
            let selected = match sort.as_deref() {
                Some("quietest") => queries::sort_pools_by_utilisation(selected, false),
                Some("busiest") => queries::sort_pools_by_utilisation(selected, true),
                _ => selected,
            };
            let selected: Vec<hklcsd::model::PoolOccupancy> = if limit == 0 {
                selected
            } else {
                selected.into_iter().take(limit).collect()
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&selected)?);
            } else {
                print!("{}", render::pool_occupancy(&selected));
            }
        }
        Command::PoolDetail {
            query,
            district,
            json,
        } => {
            let details = match &district {
                Some(name) => {
                    let slug = api::district_slug(name)
                        .with_context(|| format!("unknown district `{name}`"))?;
                    client.pool_details(slug, name).await?
                }
                None => client.all_pool_details().await.0,
            };
            let selected: Vec<&hklcsd::model::PoolDetail> = details
                .iter()
                .filter(|detail| {
                    query
                        .as_deref()
                        .is_none_or(|needle| queries::contains_ignore_case(&detail.name, needle))
                })
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&selected)?);
            } else if selected.is_empty() {
                println!("No pool detail matched.");
            } else {
                for detail in selected {
                    println!("{}", render::pool_detail(detail));
                }
            }
        }
        Command::Beaches {
            query,
            advisory,
            lang,
            json,
        } => {
            let mut beaches = client.beach_quality(lang).await?;
            if let Some(query) = &query {
                beaches.retain(|beach| queries::contains_ignore_case(&beach.name, query));
            }
            if advisory {
                beaches.retain(|beach| beach.grade.is_some_and(|grade| grade.is_advisory()));
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&beaches)?);
            } else {
                let empty = if advisory {
                    "No beach is graded Poor or worse in the current EPD feed.\n"
                } else {
                    "No graded beaches in the EPD feed.\n"
                };
                print!("{}", render::beach_quality_or(&beaches, empty));
            }
        }
        Command::BeachHistory { beach, lang, json } => {
            let beaches = client.beach_quality(lang).await?;
            let (code, name) = resolve_beach(&beaches, &beach)?;
            let tally = client.beach_tally(&code, &name, lang).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&tally)?);
            } else {
                print!("{}", render::beach_tally(&tally));
            }
        }
        Command::Bookings {
            sport,
            district,
            venue,
            date,
            limit,
            json,
        } => {
            let sessions = client.sessions(&sport).await?;
            let selected = queries::filter_sessions(
                &sessions,
                district.as_deref(),
                date.as_deref(),
                venue.as_deref(),
            );
            if json {
                let take = if limit == 0 { selected.len() } else { limit };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&selected[..take.min(selected.len())])?
                );
            } else {
                print!("{}", render::sessions(&selected, limit));
            }
        }
        Command::Programmes {
            query,
            district,
            activity_type,
            age,
            places,
            enrolment,
            limit,
            lang,
            json,
        } => {
            let programmes = client.programmes().await?;
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let filter = ProgrammeFilter {
                district,
                activity_type,
                query,
                enrolable: enrolment.then_some(today),
                min_age: age,
                with_places: places,
            };
            let selected: Vec<hklcsd::model::Programme> = programmes
                .into_iter()
                .filter(|programme| filter.matches(programme))
                .collect();
            if json {
                let take = if limit == 0 { selected.len() } else { limit };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&selected[..take.min(selected.len())])?
                );
            } else {
                print!("{}", render::programmes(&selected, lang, limit));
            }
        }
        Command::Attendance {
            beach,
            year,
            limit,
            json,
        } => {
            let rows = client.beach_attendance().await?;
            let selected: Vec<hklcsd::model::BeachAttendance> = rows
                .into_iter()
                .filter(|row| {
                    beach
                        .as_deref()
                        .is_none_or(|needle| queries::contains_ignore_case(&row.venue, needle))
                        && year.is_none_or(|year| row.year == year)
                })
                .collect();
            if json {
                let take = if limit == 0 { selected.len() } else { limit };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&selected[..take.min(selected.len())])?
                );
            } else if selected.is_empty() {
                println!("No attendance rows matched.");
            } else {
                println!("{} attendance rows\n", selected.len());
                println!("{:<6} {:<34} {:>10}  REMARKS", "YEAR", "BEACH", "VISITORS");
                for row in selected
                    .iter()
                    .take(if limit == 0 { selected.len() } else { limit })
                {
                    println!(
                        "{:<6} {:<34} {:>10}  {}",
                        row.year,
                        row.venue.chars().take(34).collect::<String>(),
                        row.attendance
                            .map(|value| value.to_string())
                            .unwrap_or_else(|| "-".into()),
                        row.remarks.as_deref().unwrap_or("")
                    );
                }
            }
        }
        Command::Catalogue { contains } => {
            let datasets = client.catalogue().await?;
            println!("{} LCSD datasets on data.gov.hk\n", datasets.len());
            for (name, title) in datasets {
                if let Some(needle) = &contains
                    && !queries::contains_ignore_case(&name, needle)
                    && !queries::contains_ignore_case(&title, needle)
                {
                    continue;
                }
                println!("{name:56} {title}");
            }
        }
        Command::Layers { .. }
        | Command::Mcp { .. }
        | Command::Completions { .. }
        | Command::Man => {
            unreachable!("handled before the client was built")
        }
    }
    Ok(())
}
