use crate::args::*;
use anyhow::{Context, Result, bail, ensure};
use mcdev_core::{evidence::Parser, ipc, service::Request};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn read_json(path: &Path) -> Result<Value> {
    let mut s = String::new();
    if path == Path::new("-") {
        io::stdin().take(1024 * 1024).read_to_string(&mut s)?;
    } else {
        File::open(path)?.take(1024 * 1024).read_to_string(&mut s)?;
    }
    serde_json::from_str(s.trim_start_matches('\u{feff}')).context("请提供 UTF-8 JSON")
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("—")
}
fn show(v: &Value) {
    if v.is_null() {
        println!("该工程暂无运行记录");
        return;
    }
    if let Some(lines) = v["lines"].as_array() {
        for line in lines {
            println!("{}", s(line))
        }
        return;
    }
    if let Some(items) = v.as_array() {
        if items.is_empty() {
            println!("暂无记录")
        }
        for item in items {
            show(item)
        }
        return;
    }
    if v["target"].is_object() {
        println!(
            "{}   {}   {}   {}",
            s(&v["id"]),
            s(&v["target"]["task"]),
            s(&v["state"]),
            s(&v["conclusion"]["summary"])
        );
        if let Some(lines) = v["conclusion"]["evidence"].as_array() {
            for line in lines {
                println!("  {}", s(line))
            }
        }
    } else if v["targets"].is_array() {
        println!(
            "{}   {}   MC {}   {}",
            s(&v["name"]),
            s(&v["loader"]),
            s(&v["minecraft"]),
            s(&v["root"])
        );
        for t in v["targets"].as_array().unwrap() {
            println!(
                "  {}  {}  {}",
                s(&t["task"]),
                s(&t["mode"]),
                if t["guessed"] == true {
                    "未验证"
                } else {
                    s(&t["source"])
                }
            )
        }
        for w in v["warnings"].as_array().unwrap() {
            println!("  ! {}", s(w))
        }
    } else if v["goal"].is_string() {
        println!(
            "{}   {}   {}   {}   v{}",
            s(&v["id"]),
            s(&v["goal"]),
            s(&v["state"]),
            s(&v["verdict"]),
            v["version"]
        );
        if let Some(items) = v["items"].as_array() {
            for item in items {
                println!("  {}  {}", s(&item["id"]), s(&item["expect"]))
            }
        }
        if let Some(rounds) = v["attempts"].as_array() {
            for round in rounds {
                if let Some(answers) = round["answers"].as_array() {
                    for a in answers {
                        println!("  {}  {}  {}", s(&a["id"]), s(&a["status"]), s(&a["note"]))
                    }
                }
            }
        }
    } else {
        println!("{}", serde_json::to_string_pretty(v).unwrap())
    }
}

async fn call(op: &str, mut args: Value, root: &Path, auto: bool) -> Result<Value> {
    args["root"] = json!(root);
    ipc::call(
        Request {
            op: op.into(),
            args,
            desktop: false,
        },
        auto,
    )
    .await
}

async fn wait(
    mut v: Value,
    root: &Path,
    exit: bool,
    timeout: u64,
    verification: bool,
) -> Result<(Value, bool)> {
    ensure!(!v.is_null(), "没有运行记录");
    let started = Instant::now();
    loop {
        let done = if verification {
            matches!(s(&v["state"]), "submitted" | "cancelled")
        } else {
            !v["endedAt"].is_null() || (!exit && v["state"] == "ready")
        };
        if done {
            return Ok((v, false));
        }
        if started.elapsed().as_secs() >= timeout {
            v["waitTimedOut"] = json!(true);
            return Ok((v, true));
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        v = if verification {
            call("verify.get", json!({"id":v["id"]}), root, true).await?
        } else {
            call("status", json!({"launchId":v["id"]}), root, true).await?
        };
    }
}

pub async fn execute(cli: &Cli) -> Result<u8> {
    let root = std::path::absolute(cli.project.as_deref().unwrap_or(Path::new(".")))?;
    let mut wait_spec = None;
    let mut auto = true;
    let mut check = false;
    let mut root = root;
    let (op, payload) = match &cli.command {
        Action::Mcp => {
            crate::mcp::serve(cli.project.as_ref().map(|_| root.as_path())).await?;
            return Ok(0);
        }
        Action::Worker => unreachable!(),
        Action::Gui => {
            let path = std::env::current_exe()?
                .with_file_name(format!("mcdev-desktop{}", std::env::consts::EXE_SUFFIX));
            let mut cmd = Command::new(&path);
            mcdev_core::supervisor::platform::background(&mut cmd);
            let child = cmd
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("未找到同目录的 MCDev 桌面程序")?;
            if cli.json {
                println!("{}", json!({"pid":child.id()}))
            }
            return Ok(0);
        }
        Action::Analyze {
            file,
            kind,
            exit_code,
        } => {
            let mut p = Parser::default();
            p.read(file, kind, true)?;
            let c = p.finish(kind, *exit_code, false);
            let data = json!(c);
            if cli.json {
                println!("{data}")
            } else {
                show(&data)
            }
            return Ok(verdict_code(&data["verdict"]));
        }
        Action::Inspect => ("inspect", json!({})),
        Action::Doctor => ("doctor", json!({})),
        Action::Config {
            java_home,
            auto_java,
            offline,
        } => {
            let java = if *auto_java {
                Some(String::new())
            } else {
                java_home
                    .as_ref()
                    .map(|p| std::path::absolute(p).map(|p| p.to_string_lossy().to_string()))
                    .transpose()?
            };
            ("config", json!({"javaHome":java,"offline":offline}))
        }
        Action::Service { action } => {
            auto = matches!(action, Service::Start);
            (
                if matches!(action, Service::Stop) {
                    "service.stop"
                } else {
                    "ping"
                },
                json!({}),
            )
        }
        Action::Projects { action } => match action {
            Some(Projects::Add { path }) => {
                root = std::path::absolute(path)?;
                ("add", json!({}))
            }
            Some(Projects::Scan { path }) => {
                if let Some(p) = path {
                    root = std::path::absolute(p)?
                }
                ("scan", json!({}))
            }
            Some(Projects::Forget) => ("forget", json!({})),
            _ => ("projects", json!({})),
        },
        Action::Launch {
            target,
            offline,
            wait,
            timeout,
        }
        | Action::Test {
            target,
            offline,
            wait,
            timeout,
        } => {
            if *wait {
                wait_spec = Some((false, *timeout, false));
                check = true
            }
            (
                "launch",
                json!({"target":target,"offline":offline,"gameTestOnly":matches!(cli.command,Action::Test{..})}),
            )
        }
        Action::Build {
            offline,
            wait,
            timeout,
        } => {
            if *wait {
                wait_spec = Some((true, *timeout, false));
                check = true
            }
            ("launch", json!({"target":"build","offline":offline}))
        }
        Action::Status { launch_id } => ("status", json!({"launchId":launch_id})),
        Action::Result {
            launch_id,
            wait,
            timeout,
        } => {
            if *wait {
                wait_spec = Some((true, *timeout, false))
            }
            check = true;
            ("result", json!({"launchId":launch_id}))
        }
        Action::Wait {
            launch_id,
            exit,
            timeout,
        } => {
            wait_spec = Some((*exit, *timeout, false));
            check = true;
            ("status", json!({"launchId":launch_id}))
        }
        Action::Logs {
            launch_id,
            tail,
            errors,
            cursor,
        } => (
            "logs",
            json!({"launchId":launch_id,"limit":tail,"errors":errors,"cursor":cursor}),
        ),
        Action::History { limit } => ("history", json!({"limit":limit})),
        Action::Stop { launch_id, force } => ("stop", json!({"launchId":launch_id,"force":force})),
        Action::Restart {
            launch_id,
            force,
            timeout,
        } => {
            let old = call(
                "stop",
                json!({"launchId":launch_id,"force":force}),
                &root,
                true,
            )
            .await?;
            let (l, timeout) = wait(old, &root, true, *timeout, false).await?;
            if timeout {
                bail!("旧实例仍在退出，未启动第二个实例")
            }
            (
                "launch",
                json!({"target":l["target"]["task"],"offline":l["offline"]}),
            )
        }
        Action::Verify { action } => match action {
            Verify::Create {
                file,
                launch_id,
                defer,
            } => (
                "verify.create",
                json!({"plan":read_json(file)?,"launchId":launch_id,"defer":defer}),
            ),
            Verify::List { pending, limit } => {
                ("verify.list", json!({"pending":pending,"limit":limit}))
            }
            Verify::Feedback { limit } => ("verify.feedback", json!({"limit":limit})),
            Verify::Start {
                id,
                batch,
                offline,
                target,
            } => (
                "verify.start",
                json!({"id":id,"batch":batch,"offline":offline,"target":target}),
            ),
            Verify::Status { id } => ("verify.get", json!({"id":id})),
            Verify::Wait { id, timeout } => {
                wait_spec = Some((false, *timeout, true));
                check = true;
                ("verify.get", json!({"id":id}))
            }
            Verify::Requeue { id, version } => {
                ("verify.requeue", json!({"id":id,"version":version}))
            }
            Verify::Cancel { id, version } => ("verify.cancel", json!({"id":id,"version":version})),
            Verify::Submit { id, file, version } => {
                let data = read_json(file)?;
                let answers = data.get("items").unwrap_or(&data);
                (
                    "verify.submit",
                    json!({"id":id,"version":version,"answers":answers}),
                )
            }
        },
    };
    let v = call(op, payload, &root, auto).await?;
    let (v, timed_out) = if let Some((exit, timeout, verification)) = wait_spec {
        wait(v, &root, exit, timeout, verification).await?
    } else {
        (v, false)
    };
    if cli.json {
        println!("{v}")
    } else {
        show(&v);
        if timed_out {
            eprintln!("等待超时，后台任务保持原状态")
        }
    }
    if timed_out {
        return Ok(3);
    }
    if check {
        if v.is_null() {
            return Ok(4);
        }
        if let Some(verdict) = v["conclusion"].get("verdict").or_else(|| v.get("verdict")) {
            return Ok(verdict_code(verdict));
        }
        if v["state"] != "ready" {
            return Ok(4);
        }
    }
    Ok(0)
}
fn verdict_code(value: &Value) -> u8 {
    match value.as_str() {
        Some("passed" | "exited") => 0,
        Some("failed" | "error" | "aborted") => 2,
        Some("warning" | "partial") => 5,
        _ => 4,
    }
}
