//! MCP server for LCSD facilities, pools, beaches, parks and bookings.
//!
//! Hand-rolled JSON-RPC 2.0 over stdio, plus a stateless streamable-HTTP transport.
//! `tools/list` answers with no credentials and no network call; a failing tool
//! returns `isError: true` inside a successful result rather than a protocol error,
//! so an LCSD outage never looks like a broken server.

use std::io::{BufRead, Write};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::api::{self, Client};
use crate::catalogue::{self, Group};
use crate::model::{Lang, Origin};
use crate::queries::{self, FacilityFilter, ProgrammeFilter};
use crate::render;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

pub const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED_VERSIONS: [&str; 2] = ["2025-06-18", "2024-11-05"];
pub const SERVER_NAME: &str = "hongkong-lcsd-skill";

/// Serve MCP over stdio until EOF.
pub async fn serve(client: Client) -> Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    eprintln!("hklcsd MCP server listening on stdio");
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(value) => dispatch(&client, &value).await,
            Err(error) => Some(error_response(
                None,
                -32700,
                &format!("parse error: {error}"),
            )),
        };
        if let Some(response) = response {
            writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Blocking entry point that builds the runtime at the top level.
///
/// Building it inside an async context would panic with "Cannot start a runtime
/// from within a runtime", which is a real MCP failure mode.
pub fn serve_blocking(client: Client) -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(serve(client))
}

/// Serve MCP's streamable HTTP transport at `POST /mcp`.
pub async fn serve_http(client: Client, address: &str, token: Option<String>) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .with_context(|| format!("binding the MCP HTTP server to {address}"))?;
    let local = listener.local_addr()?;
    if !local.ip().is_loopback() && token.is_none() {
        bail!(
            "refusing to expose the MCP server on {local} without --token (or HK_LCSD_MCP_TOKEN)"
        );
    }
    eprintln!("hklcsd MCP server listening on http://{local}/mcp");
    let client = Arc::new(client);
    let token = Arc::new(token);
    loop {
        let (stream, peer) = listener
            .accept()
            .await
            .context("accepting an MCP HTTP connection")?;
        let client = Arc::clone(&client);
        let token = Arc::clone(&token);
        tokio::spawn(async move {
            if let Err(error) = handle_http(&client, stream, token.as_deref()).await {
                eprintln!("hklcsd MCP HTTP {peer}: {error:#}");
            }
        });
    }
}

struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

async fn handle_http(client: &Client, mut stream: TcpStream, token: Option<&str>) -> Result<()> {
    let request = match read_http_request(&mut stream).await {
        Ok(request) => request,
        Err(error) => {
            respond(
                &mut stream,
                400,
                "Bad Request",
                "text/plain; charset=utf-8",
                error.to_string().as_bytes(),
                &[],
            )
            .await?;
            return Ok(());
        }
    };

    let origin = request.header("origin").unwrap_or_default().to_string();
    if !origin.is_empty() && !allowed_origin(&origin) {
        respond(
            &mut stream,
            403,
            "Forbidden",
            "text/plain; charset=utf-8",
            b"origin is not allowed\n",
            &[],
        )
        .await?;
        return Ok(());
    }
    let cors: Vec<(&str, &str)> = if origin.is_empty() {
        Vec::new()
    } else {
        vec![
            ("Access-Control-Allow-Origin", origin.as_str()),
            ("Vary", "Origin"),
            (
                "Access-Control-Allow-Headers",
                "authorization, content-type, mcp-protocol-version",
            ),
        ]
    };

    if request.method == "OPTIONS" {
        let mut headers = cors.clone();
        headers.push(("Access-Control-Allow-Methods", "POST, OPTIONS"));
        respond(
            &mut stream,
            204,
            "No Content",
            "text/plain; charset=utf-8",
            b"",
            &headers,
        )
        .await?;
        return Ok(());
    }
    if request.method != "POST" {
        let mut headers = cors.clone();
        headers.push(("Allow", "POST, OPTIONS"));
        respond(
            &mut stream,
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"use POST /mcp for JSON-RPC\n",
            &headers,
        )
        .await?;
        return Ok(());
    }
    if request.path != "/mcp" && request.path != "/" {
        respond(
            &mut stream,
            404,
            "Not Found",
            "text/plain; charset=utf-8",
            b"MCP is served at /mcp\n",
            &cors,
        )
        .await?;
        return Ok(());
    }
    if let Some(token) = token
        && !bearer_matches(request.header("authorization"), token)
    {
        let mut headers = cors.clone();
        headers.push(("WWW-Authenticate", "Bearer"));
        respond(
            &mut stream,
            401,
            "Unauthorized",
            "text/plain; charset=utf-8",
            b"a valid bearer token is required\n",
            &headers,
        )
        .await?;
        return Ok(());
    }

    let request: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(error) => {
            let response = error_response(None, -32700, &format!("parse error: {error}"));
            respond(
                &mut stream,
                200,
                "OK",
                "application/json",
                serde_json::to_string(&response)?.as_bytes(),
                &cors,
            )
            .await?;
            return Ok(());
        }
    };

    match dispatch(client, &request).await {
        Some(response) => {
            respond(
                &mut stream,
                200,
                "OK",
                "application/json",
                serde_json::to_string(&response)?.as_bytes(),
                &cors,
            )
            .await?;
        }
        None => {
            respond(
                &mut stream,
                202,
                "Accepted",
                "text/plain; charset=utf-8",
                b"",
                &cors,
            )
            .await?;
        }
    }
    Ok(())
}

async fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            bail!("request headers are too large");
        }
        let read = stream.read(&mut chunk).await.context("reading request")?;
        if read == 0 {
            bail!("connection closed before the request headers were complete");
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let headers_text = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = headers_text.lines();
    let request_line = lines.next().context("missing request line")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().context("missing method")?.to_string();
    let path = parts.next().context("missing path")?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    if length > MAX_BODY_BYTES {
        bail!("request body is too large");
    }

    let mut body = buffer[header_end + 4..].to_vec();
    if body.len() > MAX_BODY_BYTES {
        bail!("request body is too large");
    }
    while body.len() < length {
        let read = stream
            .read(&mut chunk)
            .await
            .context("reading request body")?;
        if read == 0 {
            bail!("connection closed before the request body was complete");
        }
        body.extend_from_slice(&chunk[..read]);
        if body.len() > MAX_BODY_BYTES {
            bail!("request body is too large");
        }
    }
    body.truncate(length);

    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn bearer_matches(header: Option<&str>, token: &str) -> bool {
    let Some((scheme, value)) = header.and_then(|value| value.split_once(' ')) else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let provided = value.trim().as_bytes();
    let expected = token.as_bytes();
    if provided.len() != expected.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in provided.iter().zip(expected) {
        difference |= left ^ right;
    }
    difference == 0
}

fn allowed_origin(origin: &str) -> bool {
    let Some((_, authority)) = origin.split_once("://") else {
        return false;
    };
    let authority = authority.split('/').next().unwrap_or(authority);
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let host = host.to_ascii_lowercase();
    host == "localhost" || host == "127.0.0.1" || host == "::1"
}

async fn respond(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    headers: &[(&str, &str)],
) -> Result<()> {
    let mut response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        body.len()
    );
    for (name, value) in headers {
        response.push_str(name);
        response.push_str(": ");
        response.push_str(value);
        response.push_str("\r\n");
    }
    response.push_str("\r\n");
    stream
        .write_all(response.as_bytes())
        .await
        .context("writing response headers")?;
    stream
        .write_all(body)
        .await
        .context("writing response body")?;
    stream.flush().await.context("flushing response")?;
    Ok(())
}

async fn dispatch(client: &Client, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = match request.get("method").and_then(Value::as_str) {
        Some(method) => method,
        None => {
            return Some(error_response(
                id,
                -32600,
                "invalid request: missing method",
            ));
        }
    };
    if method.starts_with("notifications/") {
        return None;
    }
    match method {
        "initialize" => Some(success(id, initialize(request.get("params")))),
        "ping" => Some(success(id, json!({}))),
        "tools/list" => Some(success(id, tools())),
        "tools/call" => Some(call(client, id, request.get("params")).await),
        other => Some(error_response(
            id,
            -32601,
            &format!("method not found: {other}"),
        )),
    }
}

fn initialize(params: Option<&Value>) -> Value {
    let requested = params
        .and_then(|value| value.get("protocolVersion"))
        .and_then(Value::as_str);
    let version = requested
        .filter(|value| SUPPORTED_VERSIONS.contains(value))
        .unwrap_or(PROTOCOL_VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": SERVER_NAME,
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

/// Every advertised tool, with its JSON Schema.
pub fn tools() -> Value {
    json!({ "tools": [
        {
            "name": "hk_lcsd_facilities",
            "description": "Search LCSD facilities by free text, district, group or layer: beaches, swimming pools, parks, barbecue sites, sports centres, pitches and courts, skateparks, pet gardens and the rest of the published layers. Returns name, district, address, coordinates, phone, opening hours and facilities. Pass lat/lon to rank by distance.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Free text matched against English and Chinese names, addresses and district."},
                    "district": {"type": "string", "description": "District substring, e.g. 'Sha Tin' or 'Wan Chai'."},
                    "group": {"type": "string", "enum": ["water", "parks", "sports", "community"], "description": "Broad grouping to search. Default: all layers."},
                    "layer": {"type": "string", "description": "One layer code, e.g. beaches, swimming-pools, bbqs, tc, sp. Use hk_lcsd_layers for the list."},
                    "has": {"type": "string", "description": "Only rows whose facilities or remarks mention this word, e.g. 'shower', 'shark prevention net'."},
                    "geocoded_only": {"type": "boolean", "description": "Only rows that carry coordinates."},
                    "lat": {"type": "number", "description": "Latitude to rank by distance."},
                    "lon": {"type": "number", "description": "Longitude to rank by distance."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows. Default 20; 0 means all."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Output language for names. Default en."}
                }
            }
        },
        {
            "name": "hk_lcsd_layers",
            "description": "List the LCSD facility layers this server can query, with code, group and payload shape. Use it to pick a layer code for hk_lcsd_facilities.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "group": {"type": "string", "enum": ["water", "parks", "sports", "community"], "description": "Restrict to one group."}
                }
            }
        },
        {
            "name": "hk_lcsd_venues",
            "description": "LCSD venues with official opening hours, phone, fax, email and page URL: beaches, pools, sports centres, major parks, libraries, museums, performance venues and district leisure services offices. Use for 'what time does X open'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Venue name or address substring."},
                    "category": {"type": "string", "description": "Category substring, e.g. 'Beaches and Swimming Pools', 'Major Parks', 'Library'."},
                    "district": {"type": "string", "description": "District substring."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows. Default 20; 0 means all."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Output language. Default en."}
                }
            }
        },
        {
            "name": "hk_lcsd_pools_live",
            "description": "Live admission figures for every LCSD public swimming pool: status (open/closed/annual maintenance), maximum capacity, current bathers, allowed admission and utilisation. Refetched on every call.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Pool or district substring."},
                    "district": {"type": "string", "description": "District substring, e.g. 'Wan Chai'."},
                    "open_only": {"type": "boolean", "description": "Only pools admitting swimmers now."},
                    "min_utilisation": {"type": "number", "description": "Minimum percent of capacity in use, e.g. 80 for 'nearly full'."},
                    "sort_by": {"type": "string", "enum": ["quietest", "busiest"], "description": "Order by utilisation: quietest first (default for 'where is it empty') or busiest first."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows; 0 means all. Applied after sorting."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Output language. Default en."}
                }
            }
        },
        {
            "name": "hk_lcsd_pool_detail",
            "description": "Pool facilities, dimensions and depths, barrier-free access, winter opening sessions and the weekly cleansing weekday for LCSD public pools, optionally for one district.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Pool name substring, e.g. 'Kennedy Town'."},
                    "district": {"type": "string", "description": "District name; limits the fetch to that pool page."}
                }
            }
        },
        {
            "name": "hk_lcsd_beach_quality",
            "description": "EPD beach water quality grading for every graded beach, with an advisory block for beaches rated Poor or Very Poor. Grades come from the official weekly grading feed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Beach name substring."},
                    "advisory_only": {"type": "boolean", "description": "Only beaches graded Poor or worse."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Output language. Default en."}
                }
            }
        },
        {
            "name": "hk_lcsd_beach_history",
            "description": "One beach's sampling history for the current year: every sampling date with its grade and E. coli count per 100 ml, plus the year-to-date tally. Use code from hk_lcsd_beach_quality (e.g. CAS, CW2) or a beach name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "beach": {"type": "string", "description": "Beach name or EPD report code, e.g. 'Repulse Bay' or 'REP'."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Report language. Default en."}
                },
                "required": ["beach"]
            }
        },
        {
            "name": "hk_lcsd_bookings",
            "description": "Live free booking slots from SmartPLAY for tennis, badminton, basketball and volleyball: venue, district, date, session time and number of free courts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sport": {"type": "string", "enum": ["tennis", "badminton", "basketball", "volleyball"], "description": "Sport feed. Default tennis."},
                    "district": {"type": "string", "description": "District substring."},
                    "venue": {"type": "string", "description": "Venue name substring."},
                    "date": {"type": "string", "description": "Exact date, YYYY-MM-DD."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows. Default 40; 0 means all."}
                }
            }
        },
        {
            "name": "hk_lcsd_programmes",
            "description": "LCSD community recreation and sports programmes with venue, dates, fee, quota, places left, age range and enrolment window or walk-in entry.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Programme name or venue substring."},
                    "district": {"type": "string", "description": "District substring."},
                    "activity_type": {"type": "string", "description": "Activity type substring, e.g. 'Swimming', 'Fitness'."},
                    "age": {"type": "integer", "description": "Only programmes open to this age."},
                    "with_places": {"type": "boolean", "description": "Only programmes with places left."},
                    "open_enrolment_only": {"type": "boolean", "description": "Only programmes whose enrolment window is open today."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows. Default 20; 0 means all."},
                    "lang": {"type": "string", "enum": ["en", "zh"], "description": "Output language. Default en."}
                }
            }
        },
        {
            "name": "hk_lcsd_beach_attendance",
            "description": "Yearly attendance for each gazetted beach, with remarks such as 'Lifeguard services not available'. Use for popularity comparisons between beaches.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "beach": {"type": "string", "description": "Beach name substring."},
                    "year": {"type": "integer", "description": "Only this year."},
                    "limit": {"type": "integer", "minimum": 0, "description": "Maximum rows. Default 30; 0 means all."}
                }
            }
        }
    ]})
}

async fn call(client: &Client, id: Option<Value>, params: Option<&Value>) -> Value {
    let name = params
        .and_then(|params| params.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = params
        .and_then(|params| params.get("arguments"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    match run(client, name, &arguments).await {
        Ok(text) => success(
            id,
            json!({
                "content": [{ "type": "text", "text": text }],
                "isError": false
            }),
        ),
        Err(error) => success(
            id,
            json!({
                "content": [{ "type": "text", "text": format!("{error:#}") }],
                "isError": true
            }),
        ),
    }
}

fn lang_from(arguments: &Value) -> Lang {
    arguments
        .get("lang")
        .and_then(Value::as_str)
        .and_then(Lang::parse)
        .unwrap_or(Lang::En)
}

fn string_arg(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn number_arg(arguments: &Value, key: &str) -> Option<f64> {
    arguments.get(key).and_then(Value::as_f64)
}

fn integer_arg(arguments: &Value, key: &str) -> Option<u32> {
    arguments
        .get(key)
        .and_then(Value::as_u64)
        .map(|value| value as u32)
}

fn bool_arg(arguments: &Value, key: &str) -> bool {
    arguments.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Run one tool by name. Public so tests can exercise the handlers offline.
pub async fn run(client: &Client, name: &str, arguments: &Value) -> Result<String> {
    let lang = lang_from(arguments);
    match name {
        "hk_lcsd_layers" => {
            let group = string_arg(arguments, "group").and_then(|raw| Group::parse(&raw));
            Ok(render::layers(&catalogue::in_group(group)))
        }
        "hk_lcsd_facilities" => {
            let group = string_arg(arguments, "group").and_then(|raw| Group::parse(&raw));
            let filter = FacilityFilter {
                query: string_arg(arguments, "query"),
                district: string_arg(arguments, "district"),
                group,
                layer: string_arg(arguments, "layer"),
                geocoded_only: bool_arg(arguments, "geocoded_only"),
                has: string_arg(arguments, "has"),
            };
            let facilities = match &filter.layer {
                Some(code) => {
                    let layer = catalogue::find(code).with_context(|| {
                        format!("unknown layer `{code}`; run hk_lcsd_layers for the list")
                    })?;
                    client.facilities(layer).await?
                }
                None => {
                    let (rows, errors) = client
                        .facilities_in(filter.group, filter.geocoded_only)
                        .await;
                    if rows.is_empty() && !errors.is_empty() {
                        let detail = errors
                            .iter()
                            .map(|(layer, error)| format!("{layer}: {error}"))
                            .collect::<Vec<_>>()
                            .join("; ");
                        bail!("every facility layer failed: {detail}");
                    }
                    rows
                }
            };
            let origin = match (number_arg(arguments, "lat"), number_arg(arguments, "lon")) {
                (Some(latitude), Some(longitude)) => Some(Origin {
                    latitude,
                    longitude,
                }),
                _ => None,
            };
            let limit = integer_arg(arguments, "limit").unwrap_or(20) as usize;
            let ranked = queries::rank_facilities(facilities, &filter, origin, limit);
            Ok(render::facilities(&ranked, lang, 0))
        }
        "hk_lcsd_venues" => {
            let venues = client.venues().await?;
            let selected = queries::filter_venues(
                &venues,
                string_arg(arguments, "query").as_deref(),
                string_arg(arguments, "category").as_deref(),
                string_arg(arguments, "district").as_deref(),
            );
            let limit = integer_arg(arguments, "limit").unwrap_or(20) as usize;
            Ok(render::venues(&selected, lang, limit))
        }
        "hk_lcsd_pools_live" => {
            let pools = client.pool_occupancy(lang).await?;
            let selected = queries::filter_pools(
                &pools,
                string_arg(arguments, "query").as_deref(),
                string_arg(arguments, "district").as_deref(),
                bool_arg(arguments, "open_only"),
            );
            let selected = match number_arg(arguments, "min_utilisation") {
                Some(threshold) => queries::crowded_pools(&selected, threshold),
                None => selected,
            };
            let selected = match string_arg(arguments, "sort_by").as_deref() {
                Some("quietest") => queries::sort_pools_by_utilisation(selected, false),
                Some("busiest") => queries::sort_pools_by_utilisation(selected, true),
                _ => selected,
            };
            let limit = integer_arg(arguments, "limit").unwrap_or(0) as usize;
            let selected: Vec<crate::model::PoolOccupancy> = if limit == 0 {
                selected
            } else {
                selected.into_iter().take(limit).collect()
            };
            Ok(render::pool_occupancy(&selected))
        }
        "hk_lcsd_pool_detail" => {
            let district = string_arg(arguments, "district");
            let details = match &district {
                Some(name) => {
                    let slug = api::district_slug(name)
                        .with_context(|| format!("unknown district `{name}`"))?;
                    client.pool_details(slug, name).await?
                }
                None => client.all_pool_details().await.0,
            };
            let query = string_arg(arguments, "query");
            let selected: Vec<&crate::model::PoolDetail> = details
                .iter()
                .filter(|detail| {
                    query
                        .as_deref()
                        .is_none_or(|needle| queries::contains_ignore_case(&detail.name, needle))
                })
                .collect();
            if selected.is_empty() {
                return Ok("No pool detail matched.".to_string());
            }
            Ok(selected
                .iter()
                .map(|detail| render::pool_detail(detail))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "hk_lcsd_beach_quality" => {
            let beaches = client.beach_quality(lang).await?;
            let query = string_arg(arguments, "query");
            let mut selected: Vec<crate::model::BeachQuality> = beaches
                .into_iter()
                .filter(|beach| {
                    query
                        .as_deref()
                        .is_none_or(|needle| queries::contains_ignore_case(&beach.name, needle))
                })
                .collect();
            if bool_arg(arguments, "advisory_only") {
                selected.retain(|beach| beach.grade.is_some_and(|grade| grade.is_advisory()));
            }
            Ok(render::beach_quality(&selected))
        }
        "hk_lcsd_beach_history" => {
            let beach = string_arg(arguments, "beach").context("`beach` is required")?;
            let (code, name) = resolve_beach(client, &beach, lang).await?;
            let tally = client.beach_tally(&code, &name, lang).await?;
            Ok(render::beach_tally(&tally))
        }
        "hk_lcsd_bookings" => {
            let sport = string_arg(arguments, "sport").unwrap_or_else(|| "tennis".into());
            let sessions = client.sessions(&sport).await?;
            let selected = queries::filter_sessions(
                &sessions,
                string_arg(arguments, "district").as_deref(),
                string_arg(arguments, "date").as_deref(),
                string_arg(arguments, "venue").as_deref(),
            );
            let limit = integer_arg(arguments, "limit").unwrap_or(40) as usize;
            Ok(render::sessions(&selected, limit))
        }
        "hk_lcsd_programmes" => {
            let programmes = client.programmes().await?;
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let filter = ProgrammeFilter {
                district: string_arg(arguments, "district"),
                activity_type: string_arg(arguments, "activity_type"),
                query: string_arg(arguments, "query"),
                enrolable: bool_arg(arguments, "open_enrolment_only").then(|| today.clone()),
                min_age: integer_arg(arguments, "age"),
                with_places: bool_arg(arguments, "with_places"),
            };
            let selected: Vec<crate::model::Programme> = programmes
                .into_iter()
                .filter(|programme| filter.matches(programme))
                .collect();
            let limit = integer_arg(arguments, "limit").unwrap_or(20) as usize;
            Ok(render::programmes(&selected, lang, limit))
        }
        "hk_lcsd_beach_attendance" => {
            let rows = client.beach_attendance().await?;
            let beach = string_arg(arguments, "beach");
            let year = integer_arg(arguments, "year").map(|year| year as u16);
            let selected: Vec<crate::model::BeachAttendance> = rows
                .into_iter()
                .filter(|row| {
                    beach
                        .as_deref()
                        .is_none_or(|needle| queries::contains_ignore_case(&row.venue, needle))
                        && year.is_none_or(|year| row.year == year)
                })
                .collect();
            let limit = integer_arg(arguments, "limit").unwrap_or(30) as usize;
            Ok(render_beach_attendance(&selected, limit))
        }
        other => bail!("unknown tool: {other}"),
    }
}

fn render_beach_attendance(rows: &[crate::model::BeachAttendance], limit: usize) -> String {
    if rows.is_empty() {
        return "No attendance rows matched.".to_string();
    }
    let take = if limit == 0 { rows.len() } else { limit };
    let mut out = format!("{} attendance rows\n\n", rows.len());
    out.push_str(&format!(
        "{:<6} {:<34} {:>10}  {}\n",
        "YEAR", "BEACH", "VISITORS", "REMARKS"
    ));
    for row in rows.iter().take(take) {
        out.push_str(&format!(
            "{:<6} {:<34} {:>10}  {}\n",
            row.year,
            row.venue.chars().take(34).collect::<String>(),
            row.attendance
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".into()),
            row.remarks.as_deref().unwrap_or("")
        ));
    }
    out
}

/// Accept either a beach name or an EPD report code.
async fn resolve_beach(
    client: &Client,
    name_or_code: &str,
    lang: Lang,
) -> Result<(String, String)> {
    if name_or_code
        .chars()
        .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
        && name_or_code.len() <= 4
    {
        return Ok((name_or_code.to_string(), name_or_code.to_string()));
    }
    let beaches = client.beach_quality(lang).await?;
    let beach = beaches
        .iter()
        .find(|beach| queries::contains_ignore_case(&beach.name, name_or_code))
        .with_context(|| {
            format!(
                "no graded beach matches `{name_or_code}`; the EPD feed lists {} beaches",
                beaches.len()
            )
        })?;
    let code = beach
        .code
        .clone()
        .with_context(|| format!("the feed entry for {} has no report code", beach.name))?;
    Ok((code, beach.name.clone()))
}

pub fn success(id: Option<Value>, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub fn error_response(id: Option<Value>, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_list_is_offline_and_complete() {
        let listed = tools();
        let tools = listed["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 10);
        for tool in tools {
            assert!(tool["name"].as_str().unwrap().starts_with("hk_lcsd_"));
            assert!(tool["description"].as_str().unwrap().len() > 40);
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn tool_names_are_unique() {
        let listed = tools();
        let mut names: Vec<String> = listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
    }

    #[test]
    fn initialize_negotiates_a_supported_version() {
        let result = initialize(Some(&json!({ "protocolVersion": "2024-11-05" })));
        assert_eq!(result["protocolVersion"], "2024-11-05");
        assert_eq!(result["serverInfo"]["name"], SERVER_NAME);

        let fallback = initialize(Some(&json!({ "protocolVersion": "1999-01-01" })));
        assert_eq!(fallback["protocolVersion"], PROTOCOL_VERSION);
    }

    #[test]
    fn bearer_comparison_is_exact() {
        assert!(bearer_matches(Some("Bearer abc"), "abc"));
        assert!(!bearer_matches(Some("Bearer abd"), "abc"));
        assert!(!bearer_matches(Some("Basic abc"), "abc"));
        assert!(!bearer_matches(None, "abc"));
    }

    #[test]
    fn loopback_origins_only() {
        assert!(allowed_origin("http://localhost:3000"));
        assert!(allowed_origin("http://127.0.0.1"));
        assert!(!allowed_origin("https://evil.example"));
    }

    #[test]
    fn unknown_tool_is_reported_as_a_tool_error() {
        let client = Client::new().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let error = runtime
            .block_on(run(&client, "hk_not_a_tool", &json!({})))
            .unwrap_err();
        assert!(error.to_string().contains("unknown tool"));
    }

    #[test]
    fn layers_tool_needs_no_network() {
        let client = Client::new().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let text = runtime
            .block_on(run(&client, "hk_lcsd_layers", &json!({"group": "water"})))
            .unwrap();
        assert!(text.contains("beaches"));
        assert!(!text.contains("bbqs"));
    }

    #[test]
    fn unknown_layer_fails_with_a_hint() {
        let client = Client::new().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let error = runtime
            .block_on(run(
                &client,
                "hk_lcsd_facilities",
                &json!({"layer": "not-real"}),
            ))
            .unwrap_err();
        assert!(format!("{error:#}").contains("hk_lcsd_layers"));
    }
}
