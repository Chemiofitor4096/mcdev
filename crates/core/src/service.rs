//! Single writer for the CLI and desktop. Serialized mutations keep project launches atomic.
use crate::{
    evidence,
    project::{self, Project},
    store::Store,
    supervisor::{Launch, Live},
    verify::{Answer, Verification},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Request {
    pub op: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default)]
    pub desktop: bool,
}
fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str().filter(|s| !s.is_empty())
}
fn required<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    text(v, key).with_context(|| format!("缺少 {key}"))
}
fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}
fn count(v: &Value, key: &str, default: u64, max: u64) -> usize {
    v[key].as_u64().unwrap_or(default).clamp(1, max) as usize
}

pub struct Manager {
    pub home: PathBuf,
    db: Store,
    live: HashMap<String, Live>,
    pub shutdown: bool,
    pub last_error: Option<String>,
}

impl Manager {
    pub fn open(home: &Path) -> Result<Self> {
        let db = Store::open(home)?;
        let live = db
            .active()?
            .into_iter()
            .map(|l| (l.project_id.clone(), Live::reconcile(home, l)))
            .collect();
        let mut mgr = Self {
            home: home.to_owned(),
            db,
            live,
            shutdown: false,
            last_error: None,
        };
        mgr.tick();
        Ok(mgr)
    }
    pub fn tick(&mut self) {
        let mut ended = vec![];
        for (key, live) in &mut self.live {
            let result = (|| -> Result<()> {
                let changed = live.poll()?;
                if changed || !live.launch.active() {
                    self.db.save(&live.launch)?
                }
                if !live.launch.active() {
                    ended.push(key.clone())
                }
                Ok(())
            })();
            if let Err(e) = result {
                self.last_error = Some(format!("{} · {e:#}", live.launch.id))
            }
        }
        for key in ended {
            self.live.remove(&key);
        }
    }

    fn project(&self, a: &Value, refresh: bool) -> Result<Project> {
        let old = if let Some(id) = text(a, "projectId") {
            self.db
                .get::<Project>(id)?
                .context("未登记该工程，请重新选择目录")?
        } else {
            let path = project::find_root(Path::new(required(a, "root")?))?;
            match self.db.get::<Project>(&project::key(&path))? {
                Some(old) => old,
                None => {
                    let project = project::inspect(&path)?;
                    self.db.save(&project)?;
                    return Ok(project);
                }
            }
        };
        if !refresh {
            return Ok(old);
        }
        let p = old.refresh()?;
        self.db.save(&p)?;
        Ok(p)
    }
    fn run(&self, p: &Project, a: &Value) -> Result<Option<Launch>> {
        if let Some(id) = text(a, "launchId") {
            let launch = self.db.get::<Launch>(id)?.context("没有该运行实例")?;
            ensure!(launch.project_id == p.id, "该运行不属于当前工程");
            return Ok(Some(launch));
        }
        if let Some(l) = self.live.get(&p.id) {
            return Ok(Some(l.launch.clone()));
        }
        Ok(self.db.list::<Launch>(Some(&p.id), 1)?.into_iter().next())
    }
    fn verification(&self, p: &Project, a: &Value) -> Result<Verification> {
        let record = self
            .db
            .get::<Verification>(required(a, "id")?)?
            .context("找不到验收记录")?;
        ensure!(record.project_id == p.id, "该验收不属于当前工程");
        if let Some(version) = a["version"].as_u64() {
            ensure!(
                version == record.version as u64,
                "这份验收记录已更新，请刷新后重试"
            )
        }
        Ok(record)
    }
    fn start(
        &mut self,
        p: &Project,
        name: &str,
        offline: bool,
        revision: String,
    ) -> Result<Launch> {
        if let Some(l) = self.live.get(&p.id) {
            bail!("工程已有实例 {} 正在运行，请先结束该实例", l.launch.id)
        }
        let target = p.resolve(name)?;
        ensure!(
            p.wrapper,
            "工程缺少 {}，请检查 Gradle 根目录",
            project::WRAPPER
        );
        let mut launch = Launch::new(p, target, revision, offline || p.offline);
        self.db.save(&launch)?;
        match Live::start(&self.home, p, &mut launch) {
            Err(e) => {
                launch.fail(format!("{e:#}"));
                self.db.save(&launch)?;
                return Err(e);
            }
            Ok(live) => {
                self.live.insert(p.id.clone(), live);
            }
        }
        self.db.save(&launch)?;
        Ok(launch)
    }
    fn snapshot(&self) -> Result<Value> {
        let projects = self.db.list::<Project>(None, 250)?;
        let mut recent = HashMap::new();
        for p in &projects {
            if let Some(l) = self.db.list::<Launch>(Some(&p.id), 1)?.pop() {
                recent.insert(p.id.clone(), l);
            }
        }
        let mut verifications = self.db.list::<Verification>(None, 10000)?;
        verifications.retain(|v| projects.iter().any(|p| p.id == v.project_id));
        // Pending work must remain visible even after many completed test requests.
        verifications.sort_by_key(|v| !v.pending());
        verifications.truncate(300);
        let active: Vec<_> = self.live.values().map(|l| &l.launch).collect();
        Ok(
            json!({"projects":projects,"active":active,"recent":recent,"verifications":verifications,
            "service":self.info()}),
        )
    }
    fn info(&self) -> Value {
        json!({"version":env!("CARGO_PKG_VERSION"),"home":self.home,"cli":std::env::current_exe().ok(),"pid":std::process::id(),
               "active":self.live.len(),"lastError":self.last_error,"protocol":1})
    }

    pub fn handle(&mut self, request: Request) -> Result<Value> {
        let Request {
            op,
            args: a,
            desktop,
        } = request;
        self.tick();
        match op.as_str() {
            "ping" => return Ok(self.info()),
            "service.stop" => {
                ensure!(self.live.is_empty(), "仍有运行实例，服务将继续托管");
                self.shutdown = true;
                return Ok(json!({"stopped":true}));
            }
            "snapshot" => {
                ensure!(desktop, "保留给桌面端");
                return self.snapshot();
            }
            "projects.summary" => {
                let projects = self.db.list::<Project>(None, 250)?;
                let rows:Vec<_>=projects.iter().map(|p| {
                    let active=self.live.get(&p.id).map(|r|json!({"launchId":r.launch.id,"state":r.launch.state,"target":r.launch.target.task,"humanControl":r.launch.human_control}));
                    json!({"projectId":p.id,"name":p.name,"root":p.root,"loader":p.loader,"minecraft":p.minecraft,"modulePath":p.module_path,"active":active})
                }).collect();
                return Ok(json!(rows));
            }
            "projects" => return Ok(json!(self.db.list::<Project>(None, 250)?)),
            "jdks" => return Ok(json!(project::jdks())),
            "scan" => return Ok(json!(project::scan(Path::new(required(&a, "root")?))?)),
            "add" => {
                let mut list = project::scan(Path::new(required(&a, "root")?))?;
                for p in &mut list {
                    if let Some(old) = self.db.get::<Project>(&p.id)? {
                        p.added_at = old.added_at;
                        p.offline = old.offline;
                        if old.java_home.is_some() {
                            p.java_home = old.java_home
                        }
                    }
                }
                self.db.save_all(&list)?;
                return Ok(json!(list));
            }
            _ => {}
        }
        let mut p = self.project(
            &a,
            matches!(
                op.as_str(),
                "launch" | "inspect" | "verify.start" | "doctor" | "config" | "verify.create"
            ),
        )?;
        let key = &p.id;
        match op.as_str() {
            "inspect" => Ok(json!(p)),
            "revision" => Ok(json!({"revision":p.revision()?})),
            "doctor" => Ok(
                json!({"project":p,"revision":p.revision()?,"jdks":project::jdks(),"service":self.info()}),
            ),
            "config" => {
                if let Some(v) = a["offline"].as_bool() {
                    p.offline = v
                }
                if let Some(s) = a["javaHome"].as_str() {
                    p.java_home = if s.is_empty() {
                        None
                    } else {
                        Some(project::jdk(Path::new(s))?.home)
                    }
                }
                self.db.save(&p)?;
                Ok(json!(p))
            }
            "forget" => {
                ensure!(!self.live.contains_key(key), "请先停止运行");
                ensure!(
                    !self
                        .db
                        .list::<Verification>(Some(key), 10000)?
                        .iter()
                        .any(|r| r.pending()),
                    "还有待处理的验收任务"
                );
                self.db.forget_project(key)?;
                Ok(json!({"removed":key}))
            }
            "launch" => {
                let name = text(&a, "target").unwrap_or("client");
                if flag(&a, "gameTestOnly") {
                    ensure!(
                        p.resolve(name)?.kind == "gametest",
                        "test 仅支持 GameTest 目标"
                    )
                }
                let launch = self.start(&p, name, flag(&a, "offline"), p.revision()?)?;
                Ok(json!(launch))
            }
            "history" => Ok(json!(
                self.db
                    .list::<Launch>(Some(key), count(&a, "limit", 40, 250))?
            )),
            "status" | "result" => Ok(json!(self.run(&p, &a)?)),
            "stop" | "focus" | "control" => {
                let live = self.live.get_mut(key).context("当前工程没有活动实例")?;
                if let Some(id) = text(&a, "launchId") {
                    ensure!(live.launch.id == id, "运行实例已改变，拒绝操作")
                }
                match op.as_str() {
                    "control" => {
                        ensure!(desktop, "请在桌面端切换接管状态");
                        live.launch.human_control = flag(&a, "human")
                    }
                    "focus" => {
                        ensure!(desktop, "请在桌面端切回游戏");
                        live.focus()?
                    }
                    _ => {
                        ensure!(
                            desktop || !live.launch.human_control,
                            "真人已接管，无法从 CLI 停止本轮游戏"
                        );
                        live.stop(flag(&a, "force"))?;
                    }
                }
                self.db.save(&live.launch)?;
                Ok(json!(live.launch))
            }
            "logs" => {
                let l = self.run(&p, &a)?.context("该工程还没有运行记录")?;
                let page = evidence::page(
                    &l.log(&self.home),
                    a["cursor"].as_u64(),
                    count(&a, "limit", 80, 500),
                    flag(&a, "errors"),
                    !l.active(),
                )?;
                Ok(
                    json!({"launchId":l.id,"lines":page.lines,"nextCursor":page.next_cursor,"hasMore":page.has_more,"state":l.state,"conclusion":l.conclusion}),
                )
            }
            "verify.create" => {
                let plan = serde_json::from_value(a["plan"].clone())
                    .context("清单格式错误，需要 goal 和 items")?;
                let mut v = Verification::create(&p, plan, p.revision()?)?;
                if let Some(id) = text(&a, "launchId") {
                    let l = self.live.get(key).context("指定的客户端没有运行")?;
                    ensure!(l.launch.id == id, "指定的运行实例不属于当前工程或已经退出");
                    v.bind(&l.launch)?;
                } else if let Some(l) = self.live.get(key)
                    && !flag(&a, "defer")
                    && l.launch.revision == v.revision
                    && l.launch.target.kind == "client"
                    && !l.launch.stop_requested
                {
                    v.bind(&l.launch)?
                }
                self.db.save(&v)?;
                Ok(json!(v))
            }
            "verify.list" | "verify.feedback" => {
                let mut list = self.db.list::<Verification>(Some(key), 10000)?;
                if op == "verify.feedback" {
                    list.retain(|r| r.attempts.iter().any(|at| at.submitted_at.is_some()))
                } else if flag(&a, "pending") {
                    list.retain(|r| r.pending())
                }
                list.truncate(count(&a, "limit", 100, 500));
                Ok(json!(list))
            }
            "verify.get" => Ok(json!(self.verification(&p, &a)?)),
            "verify.start" => {
                let mut v = self.verification(&p, &a)?;
                ensure!(v.pending(), "验收已结束，需要重新安排");
                let revision = p.revision()?;
                ensure!(
                    revision == v.revision,
                    "工程源码已变化。请先核对版本，再重新安排这份清单"
                );
                let launch = match self.live.get(key) {
                    Some(l) => l.launch.clone(),
                    None => {
                        let target = text(&a, "target").unwrap_or("client");
                        ensure!(p.resolve(target)?.kind == "client", "验收只能启动客户端");
                        self.start(&p, target, flag(&a, "offline"), revision)?
                    }
                };
                v.bind(&launch)?;
                let mut records = vec![v];
                if flag(&a, "batch") {
                    for mut r in self.db.list::<Verification>(Some(key), 10000)? {
                        if r.id != records[0].id
                            && r.state == "pending"
                            && r.revision == launch.revision
                        {
                            r.bind(&launch)?;
                            records.push(r);
                        }
                    }
                }
                self.db.save_all(&records)?;
                if desktop && let Some(l) = self.live.get_mut(key) {
                    l.launch.human_control = true;
                    self.db.save(&l.launch)?;
                }
                Ok(json!({"launch":self.live.get(key).map(|l|&l.launch),"verifications":records}))
            }
            "verify.submit" | "verify.requeue" | "verify.cancel" => {
                let mut v = self.verification(&p, &a)?;
                ensure!(a["version"].is_u64(), "修改验收任务需要 version");
                let human = self.live.get(key).is_some_and(|l| l.launch.human_control);
                ensure!(desktop || !human, "真人接管中，禁止从 CLI 修改验收");
                match op.as_str() {
                    "verify.submit" => {
                        let answers: Vec<Answer> = serde_json::from_value(a["answers"].clone())?;
                        let mut evidence = vec![];
                        let id = v.launch_id.as_ref().context("验收缺少实际运行实例")?;
                        let l = self.db.get::<Launch>(id)?.context("对应运行已丢失")?;
                        ensure!(
                            l.project_id == p.id
                                && l.revision == v.revision
                                && l.target.kind == "client",
                            "运行与验收版本不匹配"
                        );
                        ensure!(
                            l.ready_at.is_some() || flag(&a, "confirmPlayed") && desktop,
                            "尚未检测到客户端就绪，请等待或由真人确认已实际体验"
                        );
                        if answers.iter().any(|item| item.status == "fail")
                            && let Ok(page) =
                                evidence::page(&l.log(&self.home), None, 15, false, !l.active())
                        {
                            evidence = page
                                .lines
                                .into_iter()
                                .map(|line| line.chars().take(500).collect())
                                .collect()
                        }
                        v.submit(
                            answers,
                            if desktop { "desktop" } else { "relayed" },
                            evidence,
                        )?;
                        if let Some(images) = a["attachments"].as_array().filter(|v| !v.is_empty())
                        {
                            ensure!(
                                desktop && images.len() <= 4,
                                "仅允许桌面端添加最多 4 张截图"
                            );
                            let dir = self.home.join("evidence").join(&v.id);
                            std::fs::create_dir_all(&dir)?;
                            for path in images {
                                let source = Path::new(path.as_str().context("无效的图片路径")?);
                                ensure!(
                                    source.is_file()
                                        && source.metadata()?.len() <= 16 * 1024 * 1024,
                                    "每张图片最大 16 MB"
                                );
                                let bytes = std::fs::read(source)?;
                                let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                                    "png"
                                } else if bytes.starts_with(b"\xff\xd8\xff") {
                                    "jpg"
                                } else {
                                    bail!("截图需要使用 PNG 或 JPEG 格式")
                                };
                                let path = dir.join(format!("{}.{ext}", crate::id("img")));
                                std::fs::write(&path, bytes)?;
                                v.attempts.last_mut().unwrap().attachments.push(path);
                            }
                        }
                    }
                    "verify.requeue" => v.requeue(p.revision()?),
                    _ => v.archive()?,
                }
                self.db.save(&v)?;
                Ok(json!(v))
            }
            _ => bail!("未知操作 {op}"),
        }
    }
}
