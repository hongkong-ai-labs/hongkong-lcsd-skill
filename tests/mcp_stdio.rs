//! Offline MCP stdio regression tests.
//!
//! Only requests that need no network are exercised here: a handshake, `tools/list`
//! and the error paths. The live behaviour is covered by `tests/live_smoke.rs`.
//!
//! `hklcsd mcp` must not build a Tokio runtime inside `#[tokio::main]`; these tests
//! cover both documented entry points so that regression cannot come back silently.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(20);

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Server {
    fn spawn(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn MCP server");

        let stdin = child.stdin.take().expect("child stdin");
        let stdout = child.stdout.take().expect("child stdout");
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            child,
            stdin: Some(stdin),
            lines,
        }
    }

    fn cli() -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hklcsd"));
        command.arg("mcp");
        Self::spawn(command)
    }

    fn standalone() -> Self {
        Self::spawn(Command::new(env!("CARGO_BIN_EXE_hklcsd-mcp")))
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin still open");
        writeln!(stdin, "{message}").expect("write request");
        stdin.flush().expect("flush request");
    }

    fn receive(&mut self) -> Value {
        let line = self
            .lines
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("server did not answer within {WAIT:?}"));
        serde_json::from_str(&line)
            .unwrap_or_else(|error| panic!("non-JSON line {line:?}: {error}"))
    }

    fn finish(mut self) {
        drop(self.stdin.take());
        let (sender, status) = mpsc::channel();
        let mut child = self.child;
        std::thread::spawn(move || {
            let _ = sender.send(child.wait());
        });
        let status = status
            .recv_timeout(WAIT)
            .expect("server exits after EOF")
            .expect("wait for server");
        assert!(status.success(), "server exit status: {status}");
    }
}

fn initialize(server: &mut Server) {
    server.send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "hklcsd-test", "version": "0" }
        }
    }));
    let initialize = server.receive();
    assert_eq!(initialize["id"], 1);
    assert_eq!(initialize["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        initialize["result"]["serverInfo"]["name"],
        "hongkong-lcsd-skill"
    );
    server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
}

#[test]
fn cli_mcp_answers_tool_calls_without_panicking() {
    let mut server = Server::cli();
    initialize(&mut server);

    server.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let listed = server.receive();
    let tools = listed["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 10);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    assert!(names.contains(&"hk_lcsd_facilities"));
    assert!(names.contains(&"hk_lcsd_pools_live"));
    assert!(names.contains(&"hk_lcsd_beach_quality"));

    // A tool that needs no network, so the test stays offline.
    server.send(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": { "name": "hk_lcsd_layers", "arguments": { "group": "water" } }
    }));
    let called = server.receive();
    assert_eq!(called["id"], 3);
    assert_eq!(called["result"]["isError"], false);
    let text = called["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    assert!(text.contains("beaches"));
    assert!(text.contains("swimming-pools"));

    // An unknown tool is a tool error, not a protocol error.
    server.send(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": { "name": "hk_not_a_tool", "arguments": {} }
    }));
    let unknown = server.receive();
    assert_eq!(unknown["id"], 4);
    assert_eq!(unknown["result"]["isError"], true);
    assert!(unknown.get("error").is_none());

    server.finish();
}

#[test]
fn standalone_binary_pings() {
    let mut server = Server::standalone();
    initialize(&mut server);
    server.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }));
    let pong = server.receive();
    assert_eq!(pong["id"], 2);
    assert!(pong["result"].is_object());
    server.finish();
}

#[test]
fn parse_errors_do_not_kill_the_session() {
    let mut server = Server::cli();
    initialize(&mut server);

    let stdin = server.stdin.as_mut().expect("stdin");
    writeln!(stdin, "{{not json").expect("write malformed request");
    stdin.flush().expect("flush");
    let error = server.receive();
    assert_eq!(error["error"]["code"], -32700);

    // The server must still answer.
    server.send(&json!({ "jsonrpc": "2.0", "id": 9, "method": "ping" }));
    assert_eq!(server.receive()["id"], 9);
    server.finish();
}

#[test]
fn unknown_method_is_rejected_without_closing() {
    let mut server = Server::standalone();
    initialize(&mut server);
    server.send(&json!({ "jsonrpc": "2.0", "id": 5, "method": "resources/list" }));
    let response = server.receive();
    assert_eq!(response["error"]["code"], -32601);
    server.finish();
}
