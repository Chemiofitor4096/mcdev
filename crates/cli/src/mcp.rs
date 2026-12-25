//! Stdio owns its selection. An explicit -p keeps the connection pinned.
use anyhow::{Context, Result, ensure};
use mcdev_core::{ipc, project, service::Request};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};

const VERSION: &str = "2025-11-25";
#[derive(Default)]
struct Session {
    pinned: Option<std::path::PathBuf>,
    selected: Option<String>,
    initialized: bool,
}
fn tools(global: bool) -> Value {
    let project_id = json!({"type":"string","pattern":"^p-[a-f0-9]{16}$","description":"Overrides this connection’s selection for this call only."});
    let string = json!({"type":"string","minLength":1,"maxLength":200});
    let launch = json!({"type":"string","pattern":"^l-[a-f0-9]{16}$"});
    let id = json!({"type":"string","pattern":"^v-[a-f0-9]{16}$"});
    let limit = json!({"type":"integer","minimum":1,"maximum":500});
    let mut out = Vec::new();
    let mut add =
        |name: &str, description: &str, props: Value, required: &[&str], readonly: bool| {
            let mut props = props;
            if global
                && !matches!(
                    name,
                    "mc_projects" | "mc_project_open" | "mc_project_select"
                )
            {
                props["projectId"] = project_id.clone();
            }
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
    add(
        "mc_launch_list",
        "List recent launches for one project, newest first.",
        json!({"limit":{"type":"integer","minimum":1,"maximum":250}}),
        &[],
        true,
    );
    if global {
        add(
            "mc_projects",
            "List registered projects, active runs and this connection's selection.",
            json!({}),
            &[],
            true,
        );
        add(
            "mc_project_open",
            "Register a trusted Gradle directory without running it. Multiple modules require explicit selection.",
            json!({"root":{"type":"string","minLength":1,"maxLength":32767,"description":"Absolute path to the trusted project directory."}}),
            &["root"],
            false,
        );
        add(
            "mc_project_select",
            "Select a registered project for this connection only. The desktop and other connections are unchanged.",
            json!({"projectId":{"type":"string","pattern":"^p-[a-f0-9]{16}$"}}),
            &["projectId"],
            false,
        );
    }
    json!({"tools":out})
}

fn map_call(params: &Value, session: &Session) -> Result<Request> {
    let name = params["name"].as_str().context("missing tool name")?;
    let tools = tools(session.pinned.is_none());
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
            Some("string") => value.as_str().is_some_and(|s| {
                if let Some(prefix) = match key.as_str() {
                    "launchId" => Some("l-"),
                    "projectId" => Some("p-"),
                    "id" => Some("v-"),
                    _ => None,
                } {
                    return s.len() == 18
                        && s.starts_with(prefix)
                        && s.bytes()
                            .skip(2)
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'));
                }
                !s.trim().is_empty()
                    && s.chars().count() as u64 <= spec["maxLength"].as_u64().unwrap_or(200)
            }),
            _ => false,
        };
        ensure!(valid, "invalid {key}");
    }
    let op = match name {
        "mc_projects" => "projects.summary",
        "mc_project_open" => {
            let path = Path::new(args["root"].as_str().unwrap());
            ensure!(
                path.is_absolute() && path.is_dir(),
                "root 必须是已存在的工程绝对目录"
            );
            "add"
        }
        "mc_project_select" | "mc_inspect" => "inspect",
        "mc_launch_list" => "history",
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
    if let Some(root) = &session.pinned {
        args["root"] = json!(root);
    } else if !matches!(op, "add" | "projects.summary") && args.get("projectId").is_none() {
        args["projectId"] = json!(
            session
                .selected
                .as_ref()
                .context("未选择工程，请调用 mc_project_open、mc_project_select 或传 projectId")?
        );
    }
    Ok(Request {
        op: op.into(),
        args,
        desktop: false,
    })
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
async fn dispatch(session: &mut Session, params: &Value, req: Request) -> Result<Value> {
    let v = ipc::call(req, true).await?;
    match params["name"].as_str().unwrap_or_default() {
        "mc_projects" => Ok(json!({"selectedProjectId":session.selected,"projects":v})),
        "mc_project_select" => {
            session.selected = Some(v["id"].as_str().context("工程缺少 ID")?.to_owned());
            Ok(json!({"selectedProjectId":session.selected,"project":v}))
        }
        "mc_project_open" => {
            let projects = v.as_array().context("无法读取工程列表")?;
            session.selected = if projects.len() == 1 {
                projects[0]["id"].as_str().map(str::to_owned)
            } else {
                None
            };
            Ok(json!({"selectedProjectId":session.selected,"projects":projects}))
        }
        _ => Ok(v),
    }
}

async fn handle(session: &mut Session, msg: Value) -> Option<Value> {
    let id = &msg["id"];
    let method = msg.get("method")?.as_str()?;
    msg.get("id")?;
    if msg["jsonrpc"] != "2.0" {
        return Some(error(id, -32600, "invalid request"));
    }
    let params = &msg["params"];
    let result = match method {
        "initialize" => {
            session.initialized = true;
            let version = match params["protocolVersion"].as_str() {
                Some(v @ ("2024-11-05" | "2025-03-26" | "2025-06-18")) => v,
                _ => VERSION,
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"mcdev","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if !session.initialized => return Some(error(id, -32002, "initialize first")),
        "tools/list" => tools(session.pinned.is_none()),
        "tools/call" => {
            let req = match map_call(params, session) {
                Ok(req) => req,
                Err(e) => return Some(error(id, -32602, &e.to_string())),
            };
            match dispatch(session, params, req).await {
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

pub async fn serve(dir: Option<&Path>) -> Result<()> {
    let mut session = Session {
        pinned: dir.map(project::find_root).transpose()?,
        ..Session::default()
    };
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();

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
            Ok(value) => handle(&mut session, value).await,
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
            assert!(
                map_call(
                    &v,
                    &Session {
                        selected: Some("p-0000000000000000".into()),
                        ..Session::default()
                    }
                )
                .is_err()
            )
        }
    }
    #[tokio::test]
    async fn init_and_list() {
        let mut session = Session::default();
        let req = |method: &str| json!({"id":1,"jsonrpc":"2.0","method":method});
        assert!(handle(&mut session,req("initialize")).await.unwrap()["result"]["capabilities"]["tools"].is_object());
        assert_eq!(
            handle(&mut session, req("tools/list")).await.unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            11
        );
        assert!(
            handle(
                &mut session,
                json!({"method":"notifications/initialized","jsonrpc":"2.0"}),
            )
            .await
            .is_none()
        );
    }
}
