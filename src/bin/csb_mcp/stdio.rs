use super::{MCP_VERSION, brief::Brief, report::InteractiveReport};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

const MAX_FRAME: usize = 16 * 1024;
const REVIEW: &str = "review_commits";
const REPORT: &str = "generate_interactive_report";

pub(super) enum Tool {
    Review,
    Report,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum ToolOutput {
    Brief(Brief),
    Report(InteractiveReport),
}

impl ToolOutput {
    fn text(&self) -> String {
        match self {
            Self::Brief(brief) => brief.text(),
            Self::Report(report) => report.text(),
        }
    }
}
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

#[derive(Default)]
struct Session {
    version: Option<&'static str>,
    ready: bool,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

fn tool(name: &str, description: &str, read_only: bool) -> Value {
    let commit = json!({"type":"string", "pattern":"^[0-9a-fA-F]{40}$"});
    json!({
        "name":name,
        "description":description,
        "inputSchema":{
            "type":"object", "additionalProperties":false, "required":["base","head"],
            "properties":{"base":commit,"head":commit}
        },
        "annotations":{"readOnlyHint":read_only,"destructiveHint":false,"openWorldHint":false}
    })
}

impl Session {
    fn handle(
        &mut self,
        msg: Value,
        reports_enabled: bool,
        call: &mut impl FnMut(Tool, &Value) -> Result<ToolOutput, &'static str>,
    ) -> Option<Value> {
        let id = &msg["id"];
        if msg["jsonrpc"] != "2.0"
            || !msg["method"].is_string()
            || !(id.is_null() || id.is_string() || id.is_i64() || id.is_u64())
        {
            return Some(error(&Value::Null, -32600, "Invalid request"));
        }
        let method = msg["method"].as_str()?;
        if msg.get("id").is_none() {
            if method == "notifications/initialized" && self.version.is_some() {
                self.ready = true;
            }
            return None;
        }
        if id.is_null() {
            return Some(error(id, -32600, "Invalid request ID"));
        }
        let params = &msg["params"];
        let result = match method {
            "ping" => json!({}),
            "initialize" if self.version.is_none() => {
                let Some(requested) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Expected protocolVersion"));
                };
                if !params["capabilities"].is_object()
                    || !params["clientInfo"]["name"].is_string()
                    || !params["clientInfo"]["version"].is_string()
                {
                    return Some(error(id, -32602, "Expected capabilities and clientInfo"));
                }
                let version = VERSIONS
                    .into_iter()
                    .find(|v| *v == requested)
                    .unwrap_or(VERSIONS[0]);
                self.version = Some(version);
                json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"csb-mcp","version":MCP_VERSION}})
            }
            "initialize" => return Some(error(id, -32600, "Already initialized")),
            _ if !self.ready => return Some(error(id, -32002, "Server not initialized")),
            "tools/list" => {
                let mut tools = vec![tool(
                    REVIEW,
                    "Review two committed snapshots of the configured repository. Show the four-line architecture brief first, retaining its coverage warning. Static evidence only; no source excerpts or runtime claims.",
                    true,
                )];
                if reports_enabled {
                    tools.push(tool(REPORT, "Generate an interactive HTML review only when the user asks for one. Writes private source-containing files locally. Show the full storyboard URL, including its fragment, when available; otherwise show the index.html path. Do not read or upload the report.", false));
                }
                json!({"tools":tools})
            }
            "tools/call" => {
                let selected = match params["name"].as_str() {
                    Some(REVIEW) => Tool::Review,
                    Some(REPORT) if reports_enabled => Tool::Report,
                    _ => return Some(error(id, -32602, "Unknown tool")),
                };
                match call(selected, &params["arguments"]) {
                    Ok(result) => {
                        let text = result.text();
                        let mut output =
                            json!({"content":[{"type":"text","text":text}],"isError":false});
                        if matches!(self.version, Some("2025-06-18" | "2025-11-25")) {
                            output["structuredContent"] = json!(result);
                        }
                        output
                    }
                    Err(message) => {
                        json!({"content":[{"type":"text","text":message}],"isError":true})
                    }
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub(super) fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    reports_enabled: bool,
    mut call: impl FnMut(Tool, &Value) -> Result<ToolOutput, &'static str>,
) -> io::Result<()> {
    let mut session = Session::default();
    let mut frame = Vec::new();
    loop {
        frame.clear();
        let mut too_long = false;
        loop {
            let chunk = input.fill_buf()?;
            if chunk.is_empty() {
                return Ok(());
            }
            let end = chunk.iter().position(|&byte| byte == b'\n');
            let len = end.map_or(chunk.len(), |index| index + 1);
            too_long |= frame.len() + len > MAX_FRAME;
            if !too_long {
                frame.extend_from_slice(&chunk[..len]);
            }
            input.consume(len);
            if end.is_some() {
                break;
            }
        }
        let reply = if too_long {
            Some(error(&Value::Null, -32600, "Message exceeds 16 KiB"))
        } else {
            match serde_json::from_slice(&frame) {
                Ok(message) => session.handle(message, reports_enabled, &mut call),
                Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
            }
        };
        if let Some(reply) = reply {
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}
