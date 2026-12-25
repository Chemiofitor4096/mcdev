//! Every run owns a runner, an OS process group, and its own console transcript.
//! The CLI that submits a request never holds any handles for the launch.
pub mod platform;
use crate::{
    evidence::{Conclusion, Parser},
    id, now,
    project::{self, Project, Target},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub id: String,
    pub project_id: String,
    pub root: PathBuf,
    pub revision: String,
    pub target: Target,
    pub offline: bool,
    pub java_home: Option<PathBuf>,
    pub state: String,
    pub started_at: u64,
    pub ready_at: Option<u64>,
    pub ready_evidence: Option<String>,
    pub ended_at: Option<u64>,
    pub pid: Option<u32>,
    pub gradle_exit: Option<i32>,
    pub stop_requested: bool,
    pub human_control: bool,
    pub conclusion: Option<Conclusion>,
    pub artifacts: Vec<PathBuf>,
}

impl Launch {
    pub fn new(p: &Project, t: Target, revision: String, offline: bool) -> Self {
        Self {
            id: id("l"),
            project_id: p.id.clone(),
            root: p.root.clone(),
            revision,
            target: t,
            offline,
            java_home: project::launch_jdk(p),
            state: "starting".into(),
            started_at: now(),
            ready_at: None,
            ready_evidence: None,
            ended_at: None,
            pid: None,
            gradle_exit: None,
            stop_requested: false,
            human_control: false,
            conclusion: None,
            artifacts: vec![],
        }
    }
    pub fn active(&self) -> bool {
        self.ended_at.is_none()
    }
    pub fn fail(&mut self, error: String) {
        self.state = "error".into();
        self.ended_at = Some(now());
        self.conclusion = Some(Conclusion {
            verdict: "error".into(),
            summary: error,
            ..Default::default()
        });
    }
    pub fn log(&self, home: &Path) -> PathBuf {
        home.join("runs").join(&self.id).join("console.log")
    }
    pub fn game_dirs(&self) -> Vec<PathBuf> {
        if let Some(d) = &self.target.game_dir {
            return vec![d.clone()];
        }
        let mut dirs = vec![
            self.root.join("run"),
            self.root.join("runs").join(&self.target.kind),
        ];
        if self.target.kind == "gametest" {
            dirs.push(self.root.join("runs/gameTestServer"))
        }
        dirs
    }
    pub fn archive_artifacts(&self, run_dir: &Path) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for dir in self.game_dirs() {
            for folder in ["screenshots", "crash-reports", "logs"] {
                let target = dir.join(folder);
                let Ok(full) = dunce::canonicalize(&target) else {
                    continue;
                };
                if !full.starts_with(&self.root) {
                    continue;
                }
                for file in fs::read_dir(&target).into_iter().flatten().flatten() {
                    if !file.file_type().is_ok_and(|t| t.is_file()) {
                        continue;
                    }
                    let path = file.path();
                    if !matches!(
                        path.extension().and_then(|v| v.to_str()),
                        Some("png" | "txt" | "log")
                    ) {
                        continue;
                    }
                    let Some(ts) = file
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    else {
                        continue;
                    };
                    if ts.as_millis() >= self.started_at as u128 {
                        paths.push((std::cmp::Reverse(ts), path))
                    }
                }
            }
        }
        paths.sort();
        // Preserve evidence now. A path into the game's latest.log would silently
        // point to a different run after the next launch.
        let mut remaining = 48 * 1024 * 1024_u64;
        let mut archived = Vec::new();
        for (_, path) in paths.into_iter().take(32) {
            let Some(name) = path.file_name() else {
                continue;
            };
            let Some(folder) = path.parent().and_then(Path::file_name) else {
                continue;
            };
            let to = run_dir.join("artifacts").join(folder);
            let target = to.join(name);
            if target.exists() {
                continue;
            }
            let Ok(len) = path.metadata().map(|m| m.len()) else {
                continue;
            };
            if len > remaining || fs::create_dir_all(&to).is_err() {
                continue;
            }
            if let Ok(size) = fs::copy(&path, &target) {
                remaining = remaining.saturating_sub(size);
                archived.push(target);
            }
        }
        archived
    }
}

#[derive(Serialize, Deserialize)]
struct Spec {
    id: String,
    home: PathBuf,
    root: PathBuf,
    task: String,
    offline: bool,
    java: Option<PathBuf>,
    explicit_java: bool,
    server: bool,
}
#[derive(Deserialize, Serialize)]
struct Receipt {
    exit: Option<i32>,
    error: Option<String>,
    ended: u64,
}

fn wrapper(spec: &Spec) -> Result<Command> {
    ensure!(project::valid_task(&spec.task), "拒绝非法任务路径");
    ensure!(
        spec.root.is_absolute() && spec.root.join(project::WRAPPER).is_file(),
        "缺少项目 Gradle Wrapper"
    );
    let mut args = vec!["--no-daemon".to_owned(), "--console=plain".into()];
    if spec.offline {
        args.push("--offline".into())
    }
    if let Some(home) = &spec.java {
        project::jdk(home)?;
        let text = home.to_str().context("无法读取 JDK 路径")?;
        ensure!(
            !text.contains(['"', '%', '!', '&', '|', '<', '>', '^', '\r', '\n']),
            "JDK 路径含不支持的特殊字符"
        );
        if spec.explicit_java {
            args.push(format!("-Dorg.gradle.java.home={text}"));
        }
    }
    args.push(spec.task.clone());

    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot").context("缺少 SystemRoot")?;
        // cmd parses forward slashes in its own argv[0] as switches (including /c).
        let mut c = Command::new(PathBuf::from(system).join("System32").join("cmd.exe"));
        // Only validated task names and fixed options reach cmd. A relative wrapper also
        // keeps special characters in the project path out of the command language.
        c.args(["/d", "/v:off", "/s", "/c"]);
        let quoted = args
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(" ");
        c.raw_arg(format!("\".\\gradlew.bat {quoted}\""));
        c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        c
    };
    #[cfg(unix)]
    let mut cmd = {
        let mut c = Command::new("/bin/sh");
        c.arg("./gradlew").args(&args);
        c
    };
    if let Some(home) = &spec.java {
        cmd.env("JAVA_HOME", home);
    }
    cmd.current_dir(&spec.root).stdin(if spec.server {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    Ok(cmd)
}

/// Private subprocess mode, gated by an initial message from the job owner.
pub fn run_worker() -> Result<()> {
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let spec: Spec = serde_json::from_str(&input)?;
    ensure!(
        spec.id.len() == 18
            && spec.id.starts_with("l-")
            && spec.id[2..].bytes().all(|b| b.is_ascii_hexdigit()),
        "无效运行编号"
    );
    let dir = spec.home.join("runs").join(&spec.id);
    // Keep a second job handle for the lifetime of the wrapper, so the named object
    // remains openable even if the supervisor is replaced during a build.
    #[cfg(windows)]
    let _worker_group = platform::Group::recover(&spec.id, std::process::id())?
        .context("启动器未进入本次运行的 Windows 进程组")?;
    let lock = File::create(dir.join("runner.lock"))?;
    lock.try_lock()?;
    let result = (|| -> Result<Option<i32>> {
        let mut child = wrapper(&spec)?.spawn().context("启动项目 Wrapper 失败")?;
        loop {
            if let Some(exit) = child.try_wait()? {
                return Ok(exit.code());
            }
            if spec.server
                && dir.join("request-stop").is_file()
                && let Some(mut stdin) = child.stdin.take()
            {
                let _ = stdin.write_all(b"stop\n");
            }
            std::thread::sleep(Duration::from_millis(120))
        }
    })();
    let receipt = match result {
        Ok(exit) => Receipt {
            exit,
            error: None,
            ended: now(),
        },
        Err(e) => Receipt {
            exit: None,
            error: Some(format!("{e:#}")),
            ended: now(),
        },
    };
    let tmp = File::create(dir.join("exit.tmp"))?;
    serde_json::to_writer(&tmp, &receipt)?;
    tmp.sync_all()?;
    drop(tmp);
    fs::rename(dir.join("exit.tmp"), dir.join("exit.json"))?;
    Ok(())
}

pub struct Live {
    pub launch: Launch,
    group: Option<platform::Group>,
    child: Option<Child>,
    parser: Parser,
    dir: PathBuf,
    ready_seen: Option<u64>,
}
impl Live {
    pub fn start(home: &Path, p: &Project, launch: &mut Launch) -> Result<Self> {
        let dir = home.join("runs").join(&launch.id);
        fs::create_dir_all(&dir)?;
        let spec = Spec {
            id: launch.id.clone(),
            home: home.to_owned(),
            root: p.gradle_root.clone(),
            task: launch.target.task.clone(),
            offline: launch.offline,
            java: launch.java_home.clone(),
            explicit_java: p.java_home.is_some(),
            server: launch.target.kind == "server",
        };
        wrapper(&spec)?;
        let log = File::create(dir.join("console.log"))?;
        let mut cmd = Command::new(std::env::current_exe()?);
        platform::background(&mut cmd);
        let mut child = cmd
            .arg("__worker")
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?;
        let bootstrap = (|| -> Result<platform::Group> {
            let group = platform::Group::attach(&child, &launch.id)?;
            let mut chan = child.stdin.take().context("启动通道异常")?;
            writeln!(chan, "{}", serde_json::to_string(&spec)?)?;
            Ok(group)
        })();
        let group = match bootstrap {
            Ok(group) => group,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        launch.pid = Some(child.id());
        if launch.target.mode == "oneshot" {
            launch.state = "running".into()
        }
        Ok(Self {
            launch: launch.clone(),
            group: Some(group),
            child: Some(child),
            parser: Parser::default(),
            dir,
            ready_seen: None,
        })
    }
    pub fn reconcile(home: &Path, launch: Launch) -> Self {
        let dir = home.join("runs").join(&launch.id);
        let group = platform::Group::recover(&launch.id, launch.pid.unwrap_or_default())
            .ok()
            .flatten();
        Self {
            launch,
            group,
            child: None,
            parser: Parser::default(),
            dir,
            ready_seen: None,
        }
    }
    pub fn focus(&self) -> Result<()> {
        self.group
            .as_ref()
            .context("进程归属未知")?
            .client_window(true)
    }
    pub fn stop(&mut self, force: bool) -> Result<()> {
        let group = self
            .group
            .as_ref()
            .context("无法确认进程归属，不会终止未知进程")?;
        if force {
            group.force()?
        } else if self.launch.target.kind == "client" {
            group.client_window(false)?
        } else if self.launch.target.kind == "server" {
            File::create(self.dir.join("request-stop"))?;
        } else {
            bail!("当前任务没有安全退出接口。确认无保存风险后可显式强停本轮进程组")
        }
        self.launch.stop_requested = true;
        self.launch.state = "stopping".into();
        Ok(())
    }
    /// Returns true only when a persisted field has changed.
    pub fn poll(&mut self) -> Result<bool> {
        let mut changed = false;
        if let Some(child) = self.child.as_mut()
            && child.try_wait()?.is_some()
        {
            self.child = None
        }
        let path = self.dir.join("console.log");
        let receipt_path = self.dir.join("exit.json");
        let alive = if let Some(group) = &self.group {
            group.alive()?
        } else {
            let locked = File::open(self.dir.join("runner.lock"))
                .is_ok_and(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)));
            if locked && self.launch.state != "unmanaged" {
                self.launch.state = "unmanaged".into();
                changed = true;
            }
            locked
        };
        let ended = !alive && self.child.is_none();
        if path.is_file() {
            self.parser.read(&path, &self.launch.target.kind, ended)?
        }
        if self.launch.ready_at.is_none()
            && !ended
            && !self.launch.stop_requested
            && self.parser.ready.is_some()
        {
            let since = *self.ready_seen.get_or_insert_with(now);
            if now().saturating_sub(since) >= 2000 {
                self.launch.ready_at = Some(now());
                self.launch.ready_evidence = self.parser.ready.clone();
                if self.group.is_some() {
                    self.launch.state = "ready".into()
                }
                changed = true;
            }
        }
        if ended {
            self.launch.state = "exited".into();
            self.launch.ended_at = Some(now());
            if receipt_path.is_file() {
                let r: Receipt = serde_json::from_reader(File::open(receipt_path)?)?;
                if let Some(error) = r.error {
                    self.launch.fail(error);
                    return Ok(true);
                }
                self.launch.ended_at = Some(r.ended);
                self.launch.gradle_exit = r.exit;
            } else if !self.launch.stop_requested {
                self.launch.state = "unknown".into()
            }
            self.launch.artifacts = self.launch.archive_artifacts(&self.dir);
            self.launch.conclusion = Some(self.parser.finish(
                &self.launch.target.kind,
                self.launch.gradle_exit,
                self.launch.stop_requested,
            ));
            changed = true
        }
        Ok(changed)
    }
}
