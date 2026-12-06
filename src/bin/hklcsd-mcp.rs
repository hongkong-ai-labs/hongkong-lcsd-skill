//! `hklcsd-mcp` — Hong Kong LCSD MCP server over stdio.
//!
//! Run without arguments to speak MCP on stdio. `--version` and `--help` are
//! answered directly so the installer can compare the installed version against a
//! release tag without starting a server.

use anyhow::Result;

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("{} {}", hklcsd::mcp::SERVER_NAME, env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!(
                "hklcsd-mcp {}\n\nAn MCP server for Hong Kong LCSD beaches, pools, parks and \
                 leisure\nfacilities. With no arguments it speaks MCP over stdio.\n\n\
                 Use `hklcsd mcp --bind ADDRESS` for the streamable HTTP transport.",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        Some(other) => {
            anyhow::bail!("unexpected argument `{other}`; hklcsd-mcp takes no arguments");
        }
        None => {}
    }

    let client = hklcsd::api::Client::new()?;
    hklcsd::mcp::serve_blocking(client)
}
