//! Minimal, local stdio adapter. Projects are pinned at server startup. Never accept an
//! arbitrary workspace, shell flags, or a caller-provided desktop role from tool arguments.
use anyhow::{Context, Result, ensure};
use mcdev_core::{ipc, project, service::Request};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};

const VERSION: &str = "2025-11-25";
fn tools() -> Value {
    let string = json!({"type":"string","minLength":1,"maxLength":200});
    let launch = json!({"type":"string","pattern":"^l-[a-f0-9]{16}$"});
    let id = json!({"type":"string","pattern":"^v-[a-f0-9]{16}$"});
    let limit = json!({"type":"integer","minimum":1,"maximum":500});
    let mut out = Vec::new();
    let mut add =
        |name: &str, description: &str, props: Value, required: &[&str], readonly: bool| {
            out.push(json!({"name":name,"description":description,"inputSchema":{
            "type":"object","properties":props,"required":required,"additionalProperties":false
        },"annotations":{"readOnlyHint":readonly,"destructiveHint":name=="mc_stop"}}))
        };
    add(
        "mc_inspect",
        "Read the configured Gradle project's loader, targets and evidence. Guessed targets are unverified.",
        json!({}),
        &[],
        true,
    );
    add(
        "mc_launch",
        "Start one discovered target and return its run ID immediately. Check mc_status before starting another.",
        json!({"target":string,"offline":{"type":"boolean"}}),
        &["target"],
        false,
    );
    add(
        "mc_status",
        "Get the specified run or the current project's latest run, including evidence. Client readiness is not a test pass.",
        json!({"launchId":launch}),
        &[],
        true,
    );
    add(
        "mc_logs",
        "Read a tail or continue with nextCursor. Logs belong to one run.",
        json!({"launchId":launch,"cursor":{"type":"integer","minimum":0},"limit":limit,"errors":{"type":"boolean"}}),
        &[],
        true,
    );
    add(
        "mc_stop",
        "Ask this client or server to exit normally. Human control blocks automation.",
        json!({"launchId":launch}),
        &["launchId"],
        false,
    );
    add(
        "mc_verify_create",
        "Queue a human checklist and return immediately. Bind an explicit client only if it matches the project and revision.",
        json!({
            "goal":string,"items":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"object","additionalProperties":false,"required":["id","expect"],
            "properties":{"id":{"type":"string","minLength":1,"maxLength":64},"how":{"type":"string","maxLength":500},"expect":{"type":"string","minLength":1,"maxLength":500}}}},"launchId":launch,"defer":{"type":"boolean"}
        }),
        &["goal", "items"],
        false,
    );
    add(
        "mc_verify",
        "Read a verification by ID or recent checklists including human feedback. Pending or skipped checks are not a pass.",
        json!({"id":id,"pending":{"type":"boolean"},"limit":limit}),
        &[],
        true,
    );
    json!({"tools":out})
}

fn map_call(params: &Value, root: &Path) -> Result<Request> {
    let name = params["name"].as_str().context("missing tool name")?;
    let tools = tools();
    let tool = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .context("unknown tool")?;
    let schema = &tool["inputSchema"];
    let mut args = params.get("arguments").cloned().unwrap_or(json!({}));
    let obj = args.as_object().context("arguments must be an object")?;
    for required in schema["required"].as_array().unwrap() {
        ensure!(
            obj.contains_key(required.as_str().unwrap()),
            "missing {required}"
        );
    }
    for (key, value) in obj {
        let spec = &schema["properties"][key];
        ensure!(!spec.is_null(), "unexpected argument {key}");
        let valid = match spec["type"].as_str() {
            Some("boolean") => value.is_boolean(),
            Some("array") => value.is_array(),
            Some("integer") => value.as_u64().is_some_and(|n| {
                n >= spec["minimum"].as_u64().unwrap_or_default()
                    && n <= spec["maximum"].as_u64().unwrap_or(u64::MAX)
            }),
            Some("string") => value
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 200),
            _ => false,
        };
        ensure!(valid, "invalid {key}");
    }
    let op = match name {
        "mc_inspect" => "inspect",
        "mc_launch" => "launch",
        "mc_status" => "status",
        "mc_logs" => "logs",
        "mc_stop" => "stop",
        "mc_verify_create" => {
            ensure!(
                !(args["defer"] == true && args["launchId"].is_string()),
                "defer conflicts with launchId"
            );
            args["plan"] = json!({"items":args["items"],"goal":args["goal"]});
            "verify.create"
        }
        "mc_verify" if args["id"].is_string() => "verify.get",
        "mc_verify" => "verify.list",
        _ => unreachable!(),
    };
    args["root"] = json!(root);
    Ok(Request {
        op: op.into(),
        args,
        desktop: false,
    })
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
async fn handle(root: &Path, msg: Value, initialized: &mut bool) -> Option<Value> {
    let id = &msg["id"];
    let method = msg.get("method")?.as_str()?;
    msg.get("id")?;
    if msg["jsonrpc"] != "2.0" {
        return Some(error(id, -32600, "invalid request"));
    }
    let params = &msg["params"];
    let result = match method {
        "initialize" => {
            *initialized = true;
            let version = match params["protocolVersion"].as_str() {
                Some(v @ ("2024-11-05" | "2025-03-26" | "2025-06-18")) => v,
                _ => VERSION,
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"mcdev","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if !*initialized => return Some(error(id, -32002, "initialize first")),
        "tools/list" => tools(),
        "tools/call" => {
            let req = match map_call(params, root) {
                Ok(req) => req,
                Err(e) => return Some(error(id, -32602, &e.to_string())),
            };
            match ipc::call(req, true).await {
                Ok(v) => {
                    let data = if v.is_object() { v } else { json!({"data":v}) };
                    json!({"isError":false,"content":[{"type":"text","text":data.to_string()}],"structuredContent":data})
                }
                Err(e) => {
                    json!({"isError":true,"content":[{"type":"text","text":format!("{e:#}")}]})
                }
            }
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub async fn serve(dir: &Path) -> Result<()> {
    let root = project::find_root(dir)?;
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut initialized = false;
    loop {
        let mut bytes = Vec::new();
        let n = input
            .by_ref()
            .take(1_048_577)
            .read_until(b'\n', &mut bytes)?;
        if n == 0 {
            break;
        }
        ensure!(n <= 1_048_576, "MCP message too large");
        let response = match serde_json::from_slice(&bytes) {
            Ok(value) => handle(&root, value, &mut initialized).await,
            Err(_) => Some(error(&Value::Null, -32700, "parse error")),
        };
        if let Some(resp) = response {
            serde_json::to_writer(&mut out, &resp)?;
            writeln!(out)?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_input_outside_tool_contract() {
        for v in [
            json!({"name":"mc_status","arguments":{"projectId":"wrong"}}),
            json!({"name":"mc_launch","arguments":{"target":"client","root":"other"}}),
            json!({"name":"mc_stop","arguments":{"launchId":"l-1","force":true}}),
            json!({"name":"mc_stop","arguments":{}}),
            json!({"name":"mc_verify_create","arguments":{"goal":"a","items":[],"desktop":true}}),
        ] {
            assert!(map_call(&v, Path::new(".")).is_err())
        }
    }
    #[tokio::test]
    async fn init_and_list() {
        let mut init = false;
        let root = Path::new(".");
        let req = |method: &str| json!({"id":1,"jsonrpc":"2.0","method":method});
        assert!(handle(root,req("initialize"),&mut init).await.unwrap()["result"]["capabilities"]["tools"].is_object());
        assert_eq!(
            handle(root, req("tools/list"), &mut init).await.unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            7
        );
        assert!(
            handle(
                root,
                json!({"method":"notifications/initialized","jsonrpc":"2.0"}),
                &mut init
            )
            .await
            .is_none()
        );
    }
}
