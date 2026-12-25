//! Cross-process tests. No Java, desktop session, external network or real projects required.
use mcdev_core::{id, project::WRAPPER};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

struct Workspace {
    dir: PathBuf,
}
impl Workspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(id("mcdev-test"));
        fs::create_dir(&dir).unwrap();
        let w = Self { dir };
        for name in ["alpha", "beta"] {
            let p = w.project(name);
            fs::create_dir_all(p.join("src/main")).unwrap();
            fs::write(p.join("build.gradle"),"plugins { id 'net.neoforged.moddev' }\nneoForge { runs { client { client() } gameTestServer { type='gameTestServer' } } }").unwrap();
            fs::write(p.join(WRAPPER), fixture()).unwrap();
            fs::write(p.join("check.json"),json!({"goal":"验收交互","items":[{"id":"label","expect":"显示反馈","how":"点击按钮"}]}).to_string()).unwrap();
        }
        w
    }
    fn project(&self, name: &str) -> PathBuf {
        self.dir.join(format!("工程 {name}"))
    }
    fn cli(&self, project: &str, params: &[&str], expect: i32) -> Value {
        let output = self
            .command(&self.project(project))
            .args(params)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            output.status.code(),
            Some(expect),
            "{params:?}\n{stdout} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("invalid JSON: {stdout}"))
    }
    fn command(&self, cwd: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mcdev"));
        cmd.current_dir(cwd)
            .arg("--json")
            .env("MCDEV_HOME", self.dir.join("data"));
        cmd
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        // Only our own throwaway data home is targeted.
        for name in ["alpha", "beta"] {
            let _ = self
                .command(&self.project(name))
                .args(["stop", "--force"])
                .output();
        }
        std::thread::sleep(Duration::from_millis(250));
        let _ = self.command(&self.dir).args(["service", "stop"]).output();
        std::thread::sleep(Duration::from_millis(420));
        if self.dir.parent() == Some(std::env::temp_dir().as_path())
            && self
                .dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("mcdev-test-")
        {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(windows)]
fn fixture() -> &'static str {
    r#"@echo off
echo RUN_ARGS %*
echo --accessToken, private-fixture-value
if "%~3"==":runClient" goto :client
if "%~4"==":runClient" goto :client
echo 4 GAME TESTS COMPLETE IN 6ms
echo All 4 required tests passed
echo 1 optional tests failed
echo BUILD SUCCESSFUL
exit /b 0
:client
echo MCDEV:CLIENT_READY
powershell.exe -NoProfile -NonInteractive -Command "Start-Sleep -Seconds 45"
exit /b 0
"#
}
#[cfg(unix)]
fn fixture() -> &'static str {
    r#"echo "RUN_ARGS $*"
echo "--accessToken, private-fixture-value"
case "$*" in
    *:runClient*) echo MCDEV:CLIENT_READY; sleep 45 ;;
    *) echo '4 GAME TESTS COMPLETE IN 6ms'; echo 'All 4 required tests passed'; echo '1 optional tests failed'; echo 'BUILD SUCCESSFUL';;
esac
"#
}

#[test]
fn detached_runs_scoped_logs_and_safe_stop() {
    let w = Workspace::new();
    let run = w.cli("alpha", &["launch", "client", "--offline"], 0);
    let id = run["id"].as_str().unwrap();
    assert!(
        w.cli("alpha", &["launch", "client"], 1)["error"]
            .as_str()
            .unwrap()
            .contains(id)
    );
    assert!(w.cli("beta", &["status", "--launch-id", id], 1)["error"].is_string());
    let short = w.cli("alpha", &["wait", "--timeout", "0"], 3);
    assert_eq!(short["waitTimedOut"], true);
    let other = w.cli(
        "beta",
        &["test", "gametest", "--wait", "--timeout", "15"],
        5,
    );
    assert_eq!(other["conclusion"]["verdict"], "warning");
    let ready = w.cli("alpha", &["wait", "--timeout", "12"], 0);
    assert_eq!(ready["state"], "ready");
    assert_eq!(ready["id"], id);
    let page = w.cli("alpha", &["logs", "--cursor", "0", "--tail", "1"], 0);
    let log = page["lines"][0].as_str().unwrap();
    assert!(
        log.find("--offline").unwrap() < log.find(":runClient").unwrap(),
        "{log}"
    );
    let next = w.cli(
        "alpha",
        &["logs", "--cursor", &page["nextCursor"].to_string()],
        0,
    );
    assert!(next.to_string().contains("[redacted]"));
    assert!(!next.to_string().contains("private-fixture-value"));
    w.cli("alpha", &["service", "stop"], 1);
    w.cli("alpha", &["stop", "--launch-id", "l-wrong", "--force"], 1);
    w.cli("alpha", &["stop", "--launch-id", id, "--force"], 0);
    let end = w.cli("alpha", &["result", "--wait", "--timeout", "10"], 2);
    assert_eq!(end["conclusion"]["verdict"], "aborted");
    assert_eq!(w.cli("beta", &["status"], 0)["id"], other["id"]);
}

#[test]
fn asynchronous_queue_shared_client_and_immutable_feedback() {
    let w = Workspace::new();
    let create = || w.cli("alpha", &["verify", "create", "--file", "check.json"], 0);
    let old = create();
    let old_id = old["id"].as_str().unwrap();
    assert_eq!(old["state"], "pending");
    fs::write(w.project("alpha").join("src/main/example.txt"), "changed").unwrap();
    w.cli("alpha", &["verify", "start", old_id], 1);
    w.cli("beta", &["verify", "result", old_id], 1);
    let a = create();
    let b = create();
    let id = a["id"].as_str().unwrap();
    let group = w.cli("alpha", &["verify", "start", id, "--batch"], 0);
    assert_eq!(group["verifications"].as_array().unwrap().len(), 2);
    let other = w.cli("alpha", &["verify", "status", b["id"].as_str().unwrap()], 0);
    assert_eq!(other["launchId"], group["launch"]["id"]);
    let old_again = w.cli("alpha", &["verify", "status", old_id], 0);
    assert!(old_again["launchId"].is_null());
    let ready = w.cli("alpha", &["wait", "--timeout", "10"], 0);
    assert_eq!(ready["state"], "ready");
    w.cli("alpha", &["stop", "--force"], 0);
    w.cli("alpha", &["result", "--wait", "--timeout", "10"], 2);
    assert_eq!(
        w.cli("alpha", &["verify", "wait", id, "--timeout", "0"], 3)["state"],
        "bound"
    );
    fs::write(
        w.project("alpha").join("answers.json"),
        r#"[{"id":"label","status":"fail","note":"回归样例"}]"#,
    )
    .unwrap();
    let submit = |version: &str, code: i32| {
        w.cli(
            "alpha",
            &[
                "verify",
                "submit",
                id,
                "--file",
                "answers.json",
                "--version",
                version,
            ],
            code,
        )
    };
    submit("1", 1);
    let feedback = submit("2", 0);
    assert_eq!(feedback["verdict"], "failed");
    assert_eq!(feedback["attempts"][0]["source"], "relayed");
    assert!(
        !feedback["attempts"][0]["evidence"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    submit("3", 1);
    w.cli("alpha", &["service", "stop"], 0);
    std::thread::sleep(Duration::from_millis(600));
    let saved = w.cli("alpha", &["verify", "feedback"], 0);
    assert_eq!(saved[0]["attempts"][0]["answers"][0]["note"], "回归样例");
    let requeued = w.cli("alpha", &["verify", "requeue", id, "--version", "3"], 0);
    assert_eq!(requeued["state"], "pending");
    assert_eq!(requeued["attempts"].as_array().unwrap().len(), 1);
}

struct Mcp {
    child: std::process::Child,
    out: std::io::BufReader<std::process::ChildStdout>,
}
impl Mcp {
    fn start(w: &Workspace, pin: bool) -> Self {
        use std::process::Stdio;
        let mut cmd = w.command(&w.dir);
        if pin {
            cmd.arg("-p").arg(w.project("alpha"));
        }
        let mut child = cmd
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut client = Self { child, out };
        assert!(client.send("initialize", json!({}))["result"]["capabilities"].is_object());
        client
    }
    fn send(&mut self, method: &str, params: Value) -> Value {
        use std::io::{BufRead, Write};
        let request = json!({"id":1,"jsonrpc":"2.0","method":method,"params":params});
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.send("tools/call", json!({"name":name,"arguments":arguments}))
    }
    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        let response = self.call(name, arguments);
        assert_eq!(response["result"]["isError"], false, "{response}");
        response["result"]["structuredContent"].clone()
    }
}
impl Drop for Mcp {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_connections_isolate_selection_and_runs() {
    let w = Workspace::new();
    let mut a = Mcp::start(&w, false);
    let mut b = Mcp::start(&w, false);
    assert!(a.call("mc_launch", json!({"target":"client"}))["error"].is_object());
    let alpha =
        a.ok("mc_project_open", json!({"root":w.project("alpha")}))["selectedProjectId"].clone();
    let beta =
        b.ok("mc_project_open", json!({"root":w.project("beta")}))["selectedProjectId"].clone();
    assert!(alpha.is_string() && beta.is_string() && alpha != beta);
    assert_eq!(a.ok("mc_inspect", json!({"projectId":beta}))["id"], beta);
    assert_eq!(a.ok("mc_inspect", json!({}))["id"], alpha);
    let run = a.ok("mc_launch", json!({"target":"client"}));
    let list = b.ok("mc_projects", json!({}));
    assert_eq!(list["selectedProjectId"], beta);
    assert!(
        list["projects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["projectId"] == alpha && p["active"]["launchId"] == run["id"])
    );
    assert_eq!(
        b.call("mc_status", json!({"launchId":run["id"]}))["result"]["isError"],
        true
    );
    assert_eq!(
        b.ok("mc_project_select", json!({"projectId":alpha}))["selectedProjectId"],
        alpha
    );
    assert_eq!(
        b.ok("mc_launch_list", json!({"limit":1}))["data"][0]["id"],
        run["id"]
    );
    assert_eq!(
        a.ok("mc_project_select", json!({"projectId":beta}))["selectedProjectId"],
        beta
    );
    assert_eq!(b.ok("mc_inspect", json!({}))["id"], alpha);
    let mut pinned = Mcp::start(&w, true);
    assert_eq!(pinned.ok("mc_inspect", json!({}))["id"], alpha);
    assert_eq!(
        pinned.send("tools/list", json!({}))["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    for (name, args) in [
        ("mc_projects", json!({})),
        ("mc_inspect", json!({"projectId":beta})),
        ("mc_project_open", json!({"root":w.project("beta")})),
        ("mc_project_select", json!({"projectId":beta})),
    ] {
        assert!(pinned.call(name, args)["error"].is_object());
    }
    fs::write(w.project("beta").join("settings.gradle"), "include ':sub'").unwrap();
    fs::create_dir(w.project("beta").join("sub")).unwrap();
    fs::write(w.project("beta").join("sub/build.gradle"), "").unwrap();
    let modules = a.ok("mc_project_open", json!({"root":w.project("beta")}));
    assert_eq!(modules["projects"].as_array().unwrap().len(), 2);
    assert!(modules["selectedProjectId"].is_null());
    assert!(a.call("mc_inspect", json!({}))["error"].is_object());
}
