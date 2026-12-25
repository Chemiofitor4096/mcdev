//! Static Gradle discovery. Inspection never evaluates the build.
#[cfg(test)]
use crate::id;
use crate::{hash, now};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const WRAPPER: &str = if cfg!(windows) {
    "gradlew.bat"
} else {
    "gradlew"
};
type Props = BTreeMap<String, String>;

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub gradle_root: PathBuf,
    pub module_path: String,
    pub loader: String,
    pub minecraft: Option<String>,
    pub java: Option<u16>,
    pub java_home: Option<PathBuf>,
    pub wrapper: bool,
    pub gradle: Option<String>,
    pub offline: bool,
    pub targets: Vec<Target>,
    pub evidence: Vec<String>,
    pub warnings: Vec<String>,
    pub added_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub task: String,
    pub kind: String,
    pub mode: String,
    pub guessed: bool,
    pub source: String,
    pub game_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Jdk {
    pub home: PathBuf,
    pub major: u16,
    pub vendor: String,
}

pub fn jdk(home: &Path) -> Result<Jdk> {
    let home = dunce::canonicalize(home).context("找不到 JDK 目录")?;
    let release = props(&read(&home.join("release")));
    let version = release
        .get("JAVA_VERSION")
        .context("JDK 缺少 release 版本信息")?;
    let major = version
        .trim_start_matches("1.")
        .split(['.', '-', '_'])
        .next()
        .unwrap_or_default()
        .parse()?;
    for tool in ["javac", "java"] {
        ensure!(
            home.join("bin")
                .join(format!("{tool}{}", std::env::consts::EXE_SUFFIX))
                .is_file(),
            "JDK 缺少 {tool} 可执行文件"
        );
    }
    Ok(Jdk {
        home,
        major,
        vendor: release.get("IMPLEMENTOR").cloned().unwrap_or_default(),
    })
}

// Some Windows wrappers invoke JAVA_HOME directly without falling back to PATH.
// Supply only the launcher environment. Leave Gradle's own JVM selection intact.
pub(crate) fn launch_jdk(p: &Project) -> Option<PathBuf> {
    if p.java_home.is_some() || !cfg!(windows) {
        return p.java_home.clone();
    }
    if std::env::var_os("JAVA_HOME")
        .is_some_and(|v| !v.is_empty() && PathBuf::from(v).join("bin/java.exe").is_file())
    {
        return None;
    }
    let major = p.java?;
    jdks()
        .into_iter()
        .find(|j| j.major == major)
        .map(|j| j.home)
}

pub fn jdks() -> Vec<Jdk> {
    let mut candidates = vec![];
    if let Some(path) = std::env::var_os("JAVA_HOME") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for bin in std::env::split_paths(&path) {
            if let Ok(p) =
                dunce::canonicalize(bin.join(format!("javac{}", std::env::consts::EXE_SUFFIX)))
                && let Some(root) = p.parent().and_then(Path::parent)
            {
                candidates.push(root.to_owned())
            }
        }
    }
    let mut bases = vec![];
    if let Some(home) = dirs::home_dir() {
        bases.extend([
            home.join(".jdks"),
            home.join(".gradle/jdks"),
            home.join(".sdkman/candidates/java"),
        ]);
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        for name in ["Java", "Microsoft", "Eclipse Adoptium", "Zulu", "BellSoft"] {
            bases.push(PathBuf::from(&pf).join(name));
        }
    }
    if !cfg!(windows) {
        bases.extend([
            PathBuf::from("/usr/lib/jvm"),
            PathBuf::from("/Library/Java/JavaVirtualMachines"),
        ]);
    }
    for base in bases {
        for entry in fs::read_dir(base).into_iter().flatten().flatten().take(100) {
            let p = entry.path();
            candidates.push(if p.join("Contents/Home").exists() {
                p.join("Contents/Home")
            } else {
                p
            });
        }
    }
    let mut seen = BTreeSet::new();
    candidates
        .into_iter()
        .filter_map(|p| jdk(&p).ok())
        .filter(|j| seen.insert(j.home.clone()))
        .collect()
}

fn read(p: &Path) -> String {
    let mut buf = String::new();
    if let Ok(file) = fs::File::open(p) {
        let _ = file.take(2_000_000).read_to_string(&mut buf);
    }
    buf
}

fn file(root: &Path, stem: &str) -> Option<PathBuf> {
    [format!("{stem}.gradle"), format!("{stem}.gradle.kts")]
        .map(|s| root.join(s))
        .into_iter()
        .find(|p| p.is_file())
}
fn script(root: &Path, stem: &str) -> String {
    file(root, stem)
        .map(|p| uncomment(&read(&p)))
        .unwrap_or_default()
}

fn uncomment(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next)
                }
            } else if c == q {
                quote = None
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            for ch in chars.by_ref() {
                if ch == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(ch) = chars.next() {
                if ch == '\n' {
                    out.push(ch)
                }
                if ch == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
            out.push(' ');
        } else {
            if c == '\'' || c == '"' {
                quote = Some(c)
            }
            out.push(c)
        }
    }
    out
}

fn props(s: &str) -> Props {
    s.lines()
        .filter_map(|line| {
            let (key, v) = line.split_once('=')?;
            Some((
                key.trim().to_owned(),
                v.trim().trim_matches(['"', '\'']).to_owned(),
            ))
        })
        .collect()
}

pub fn key(root: &Path) -> String {
    let mut s = root.to_string_lossy().to_string();
    if cfg!(windows) {
        s.make_ascii_lowercase()
    }
    format!("p-{}", &hash(s.as_bytes())[..16])
}

pub fn find_root(dir: &Path) -> Result<PathBuf> {
    let path =
        dunce::canonicalize(dir).with_context(|| format!("找不到工程目录 {}", dir.display()))?;
    path.ancestors()
        .find(|p| {
            file(p, "build").is_some() || file(p, "settings").is_some() || p.join(WRAPPER).is_file()
        })
        .map(Path::to_owned)
        .context("未找到 Gradle 工程，请选择含 build.gradle 或 settings.gradle 的目录")
}

fn modules(s: &str) -> Vec<String> {
    static INCLUDE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^\s*include\s*(?:\(([^)]*)\)|([^\n;]+))").unwrap());
    static QUOTED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"["']([:a-zA-Z0-9_.-]+)["']"#).unwrap());
    INCLUDE
        .captures_iter(s)
        .flat_map(|cap| {
            let body = cap.get(1).or_else(|| cap.get(2)).unwrap().as_str();
            QUOTED
                .captures_iter(body)
                .map(|v| v[1].trim_start_matches(':').to_owned())
        })
        .filter(|p| p.split(':').all(|x| !x.is_empty() && x != "." && x != ".."))
        .collect()
}

fn gradle_root(root: &Path) -> (PathBuf, String) {
    if file(root, "settings").is_some() {
        return (root.to_owned(), String::new());
    }
    for dir in root.ancestors().skip(1).take(10) {
        if file(dir, "settings").is_none() {
            continue;
        }
        let name = root
            .strip_prefix(dir)
            .unwrap()
            .iter()
            .map(|c| c.to_string_lossy())
            .collect::<Vec<_>>()
            .join(":");
        if modules(&script(dir, "settings")).contains(&name) {
            return (dir.to_owned(), format!(":{name}"));
        }
        break;
    }
    (root.to_owned(), String::new())
}

pub fn scan(dir: &Path) -> Result<Vec<Project>> {
    let root = find_root(dir)?;
    let mut all = vec![inspect(&root)?];
    let mut seen = BTreeSet::new();
    for name in modules(&script(&root, "settings")) {
        let Ok(path) = dunce::canonicalize(root.join(name.replace(':', "/"))) else {
            continue;
        };
        if path.starts_with(&root) && file(&path, "build").is_some() && seen.insert(path.clone()) {
            all.push(inspect(&path)?)
        }
    }
    Ok(all)
}

fn rx(s: &str, p: &str) -> Option<String> {
    Regex::new(p)
        .unwrap()
        .captures(s)?
        .get(1)
        .map(|m| m.as_str().to_owned())
}

fn loader(s: &str, root: &Path) -> (&'static str, String) {
    for (needle, name) in [
        ("net.neoforged.moddev.legacyforge", "forge"),
        ("net.neoforged.moddev", "neoforge"),
        ("net.neoforged.gradle", "neoforge"),
        ("net.minecraftforge.gradle", "forge"),
        ("fabric-loom", "fabric"),
        ("net.fabricmc.fabric-loom", "fabric"),
        ("org.quiltmc.loom", "quilt"),
        ("net.neoforged:neoforge", "neoforge"),
        ("net.minecraftforge:forge", "forge"),
        ("net.fabricmc:fabric-loader", "fabric"),
    ] {
        if let Some(line) = s
            .lines()
            .position(|line| line.contains(needle) && !line.contains("apply false"))
        {
            return (
                name,
                format!("build.gradle(.kts) · {} · {}", line + 1, needle),
            );
        }
    }
    for (path, name) in [
        ("fabric.mod.json", "fabric"),
        ("META-INF/neoforge.mods.toml", "neoforge"),
        ("META-INF/mods.toml", "forge"),
        ("quilt.mod.json", "quilt"),
    ] {
        for folder in ["src/main/resources", "src/main/templates"] {
            if root.join(folder).join(path).is_file() {
                return (name, format!("{folder}/{path}"));
            }
        }
    }
    ("unknown", String::new())
}

/// Loom multi-loader modules express their platform in this extension.
fn architectury(script: &str) -> Option<&'static str> {
    let start = Regex::new(r"\barchitectury\s*\{").unwrap().find(script)?;
    let end = matching(script, start.end() - 1)?;
    let body = &script[start.end()..end];
    ["neoforge", "forge", "fabric", "quilt"]
        .into_iter()
        .find(|platform| {
            Regex::new(&format!(r"(?i)\b{platform}\s*\("))
                .unwrap()
                .is_match(body)
        })
}

fn catalog_version(base: &Path) -> Option<String> {
    let text = read(&base.join("gradle/libs.versions.toml"));
    let parsed: toml::Table = toml::from_str(&text).ok()?;
    let versions = parsed.get("versions")?;
    ["minecraft", "minecraft-version", "minecraft_version", "mc"]
        .into_iter()
        .find_map(|k| versions.get(k)?.as_str().map(str::to_owned))
}

pub fn inspect(dir: &Path) -> Result<Project> {
    let root = find_root(dir)?;
    let (base, module) = gradle_root(&root);
    let build = script(&root, "build");
    let settings = script(&root, "settings");
    let mut properties = props(&read(&base.join("gradle.properties")));
    properties.extend(props(&read(&root.join("gradle.properties"))));
    let (loader, source) = if let Some(platform) = architectury(&build) {
        (
            platform,
            format!("build.gradle(.kts) · architectury · {platform}()"),
        )
    } else {
        loader(&build, &root)
    };
    let name = rx(&settings, r#"rootProject\.name\s*=\s*["']([^"']+)["']"#).unwrap_or_else(|| {
        root.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let mut evidence = vec![];
    if !source.is_empty() {
        evidence.push(source)
    }
    let mut minecraft = None;
    for k in [
        "minecraft_version",
        "minecraftVersion",
        "mc_version",
        "mcVersion",
        "minecraft.version",
    ] {
        if let Some(value) = properties
            .get(k)
            .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
        {
            minecraft = Some(value.clone());
            evidence.push(format!("gradle.properties · {k}={value}"));
            break;
        }
    }
    if minecraft.is_none() {
        minecraft = rx(&build, r#"com\.mojang:minecraft:([\w.-]+)"#)
            .or_else(|| rx(&build, r"net\.minecraftforge:forge:([0-9.]+)-"));
        if minecraft.is_some() {
            evidence.push("build.gradle(.kts) · Minecraft dependency".into())
        }
    }
    if minecraft.is_none()
        && let Some(version) = catalog_version(&base)
    {
        minecraft = Some(version);
        evidence.push("gradle/libs.versions.toml · versions".into());
    }
    if minecraft.is_none()
        && let Some(value) = rx(
            &build,
            r#"(?s)neoForge\s*\{[^}]*?\bversion\s*=\s*["'](\d+\.\d+)\."#,
        )
    {
        minecraft = Some(
            if value
                .split('.')
                .next()
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(|major| major >= 26)
            {
                value.clone()
            } else if let Some(major) = value.strip_suffix(".0") {
                format!("1.{major}")
            } else {
                format!("1.{value}")
            },
        );
        evidence.push(format!("从 NeoForge {value}.x 推断，未验证"));
    }
    let java = rx(
        &build,
        r"(?:JavaLanguageVersion\.of\(|jvmToolchain\(|JavaVersion\.VERSION_)(\d+)",
    )
    .and_then(|n| n.parse().ok());
    if let Some(v) = java {
        evidence.push(format!("build.gradle(.kts) · Java {v}"))
    }
    let wrapper = base.join(WRAPPER).is_file();
    let gradle = rx(
        &read(&base.join("gradle/wrapper/gradle-wrapper.properties")),
        r"gradle-([0-9.]+)-(?:all|bin)\.zip",
    );
    let mut warnings = vec![];
    if !wrapper {
        warnings.push(format!("缺少 {WRAPPER}，只能检查，无法启动"))
    }
    if loader == "unknown" {
        warnings.push("未找到确定的加载器证据".into())
    }
    let targets = discover(&build, loader, &module, &root);
    // The project's JVM property belongs to Gradle. Keep MCDev's override separate,
    // so clearing it really returns control to that project.
    if properties.contains_key("org.gradle.java.home") {
        evidence.push("gradle.properties · org.gradle.java.home".into());
    }
    Ok(Project {
        id: key(&root),
        name,
        root,
        gradle_root: base,
        module_path: module,
        loader: loader.into(),
        minecraft,
        java,
        java_home: None,
        gradle,
        wrapper,
        offline: false,
        targets,
        evidence,
        warnings,
        added_at: now(),
    })
}

fn matching(s: &str, offset: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut esc = false;
    for (i, c) in s[offset..].char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if let Some(q) = quote {
            if c == '\\' {
                esc = true
            } else if c == q {
                quote = None
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + offset);
                }
            }
            _ => (),
        }
    }
    None
}

fn discover(s: &str, loader: &str, module: &str, root: &Path) -> Vec<Target> {
    let mut targets = BTreeMap::new();
    let mut add = |name: &str, body: &str, source: &str, guessed: bool| {
        if !name.is_ascii() {
            return;
        }
        let Some(first) = name.chars().next() else {
            return;
        };
        let task = if name.starts_with("run") || name == "build" {
            name.to_string()
        } else {
            format!("run{}{}", first.to_ascii_uppercase(), &name[1..])
        };
        if !valid_task(&task)
            || matches!(
                name,
                "configureEach"
                    | "all"
                    | "configure"
                    | "named"
                    | "register"
                    | "create"
                    | "withType"
                    | "whenObjectAdded"
                    | "each"
                    | "findByName"
                    | "getByName"
                    | "matching"
                    | "maybeCreate"
                    | "forEach"
                    | "afterEvaluate"
                    | "if"
                    | "for"
                    | "else"
            )
        {
            return;
        }
        let key = rx(body, r#"(?i)\btype\s*(?:=|\.set\()\s*["'](\w+)["']"#)
            .or_else(|| rx(body, r"(?i)\b(client|server|data|gameTestServer)\s*\("))
            .unwrap_or_else(|| task.clone())
            .to_ascii_lowercase();
        let kind = if key.contains("gametest") {
            "gametest"
        } else if key.contains("data") {
            "data"
        } else if key.contains("client") {
            "client"
        } else if key.contains("server") {
            "server"
        } else if key == "build" {
            "build"
        } else {
            "custom"
        };
        let mode = if matches!(kind, "gametest" | "data" | "build") {
            "oneshot"
        } else {
            "daemon"
        };
        let game_dir=rx(body,r#"(?:gameDirectory|workingDirectory|runDir)\s*(?:=|\(|\.set\()?\s*(?:(?:project\.)?file\s*\(\s*)?["']([a-zA-Z0-9_./ -]+)["']"#).and_then(|s|{
            if s.split('/').any(|part|part=="..")||s.starts_with('/'){None}else{Some(root.join(s))}
        });
        let full = format!("{module}:{task}");
        targets.entry(full.clone()).or_insert_with(|| Target {
            task: full,
            kind: kind.to_owned(),
            mode: mode.to_owned(),
            guessed,
            source: source.to_owned(),
            game_dir,
        });
    };
    let runs = Regex::new(r"\bruns\s*\{").unwrap();
    let entry=Regex::new(r#"(?:(?:create|register|named|getByName)\s*\(\s*["'](\w+)["']\s*\)|(?:val\s+)?(\w+)(?:\s+by\s+(?:creating|registering))?)\s*\{"#).unwrap();
    for m in runs.find_iter(s) {
        let Some(end) = matching(s, m.end() - 1) else {
            continue;
        };
        let block = &s[m.end()..end];
        let mut cur = 0;
        while let Some(c) = entry.captures_at(block, cur) {
            let start = c.get(0).unwrap().end() - 1;
            let Some(finish) = matching(block, start) else {
                break;
            };
            let name = c.get(1).or_else(|| c.get(2)).unwrap().as_str();
            add(name, &block[start + 1..finish], "gradle-runs", false);
            cur = finish + 1;
        }
    }
    let registered=Regex::new(r#"\b(?:tasks\.(?:register|create|named)(?:<[^>]+>)?\s*\(\s*["']|task\s+)(run[A-Za-z0-9_]+)\b"#).unwrap();
    for c in registered.captures_iter(s) {
        add(&c[1], "", "gradle-task", false)
    }
    for folder in [root.join(".idea/runConfigurations"), root.join(".run")] {
        for entry in fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .take(100)
        {
            let path = entry.path();
            if !path.extension().is_some_and(|x| x == "xml")
                || !entry.file_type().is_ok_and(|f| f.is_file())
            {
                continue;
            }
            let text = read(&path);
            if let Some(task) = rx(&text, r#"(?:value|name)=":?(run[A-Za-z0-9_]+)""#) {
                add(&task, "", "idea-run-config", false)
            }
        }
    }
    if matches!(loader, "forge" | "neoforge" | "fabric" | "quilt") {
        for name in ["client", "server"] {
            add(name, "", "loader-convention", true)
        }
    }
    add("build", "", "gradle-convention", true);
    let mut out: Vec<_> = targets.into_values().collect();
    out.sort_by_key(|t| match t.kind.as_str() {
        "client" => 0,
        "gametest" => 1,
        "server" => 2,
        "data" => 3,
        "build" => 5,
        _ => 4,
    });
    out
}

pub fn valid_task(task: &str) -> bool {
    static TASK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?::[A-Za-z0-9_.-]+)*:?(?:run[A-Za-z0-9_]+|build)$").unwrap()
    });
    TASK.is_match(task)
}
impl Project {
    pub fn resolve(&self, name: &str) -> Result<Target> {
        let mut matches = self.targets.iter().filter(|t| {
            t.task == name
                || t.task.rsplit(':').next() == Some(name)
                || t.kind.eq_ignore_ascii_case(name)
        });
        let t = matches
            .next()
            .with_context(|| format!("没有找到目标 {name}，请用 inspect 查看该工程的目标"))?;
        if matches.next().is_some() {
            bail!("有多个 {name} 目标，请指定完整 Gradle 任务路径")
        }
        ensure!(valid_task(&t.task), "无效任务");
        Ok(t.clone())
    }

    pub fn refresh(&self) -> Result<Self> {
        let mut p = inspect(&self.root)?;
        ensure!(p.id == self.id, "工程目录已改变，请重新添加");
        p.added_at = self.added_at;
        p.offline = self.offline;
        if self.java_home.is_some() {
            p.java_home = self.java_home.clone()
        }
        Ok(p)
    }

    /// Stable identity for source + build inputs. Deliberately excludes mutable game worlds,
    /// logs, generated build outputs, Gradle caches and the verification plan itself.
    pub fn revision(&self) -> Result<String> {
        let mut hasher = Sha256::new();
        let mut pending = vec![self.gradle_root.clone()];
        let mut files = Vec::new();
        while let Some(dir) = pending.pop() {
            let relative = dir.strip_prefix(&self.gradle_root)?;
            let source = relative.components().any(|p| {
                matches!(
                    p.as_os_str().to_str(),
                    Some("src" | "gradle" | "buildSrc" | "build-logic")
                )
            });
            for entry in
                fs::read_dir(&dir).with_context(|| format!("无法读取 {}", dir.display()))?
            {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_string();
                let ty = entry.file_type()?;
                if ty.is_dir() {
                    let in_src = relative.components().any(|v| v.as_os_str() == "src");
                    if in_src
                        || (!name.starts_with('.')
                            && !matches!(
                                name.as_str(),
                                "build"
                                    | "runs"
                                    | "run"
                                    | "target"
                                    | "out"
                                    | "node_modules"
                                    | "logs"
                                    | "saves"
                                    | "crash-reports"
                                    | "screenshots"
                                    | "cache"
                                    | "dist"
                            )
                            && (source || relative.components().count() < 6))
                    {
                        pending.push(entry.path())
                    }
                } else if ty.is_file()
                    && (source
                        || matches!(
                            name.as_str(),
                            "gradlew" | "gradlew.bat" | "gradle.properties" | "gradle.lockfile"
                        )
                        || name.ends_with(".gradle")
                        || name.ends_with(".gradle.kts"))
                {
                    files.push(entry.path());
                    ensure!(files.len() < 100_000, "工程文件过多，无法确认版本");
                }
            }
        }
        files.sort();
        let mut buf = vec![0; 64 * 1024];
        for path in files {
            hasher.update(
                path.strip_prefix(&self.gradle_root)?
                    .to_string_lossy()
                    .as_bytes(),
            );
            hasher.update([0]);
            let mut file = fs::File::open(&path)?;
            hasher.update(file.metadata()?.len().to_le_bytes());
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n])
            }
        }
        Ok(format!("{:x}", hasher.finalize())[..20].to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_safety() {
        for bad in [
            ":client:runServer -Pkey",
            ":run",
            "build&dir",
            "--offline",
            ":foo&:build",
            "runClient\n",
            "runClient|a",
        ] {
            assert!(!valid_task(bad), "{bad}")
        }
    }
    #[test]
    fn discovers_blocks() {
        let build = uncomment(
            r#"// runs { ghost {} }
        neoForge { runs { configureEach { client {} } client { client(); gameDirectory = file("runs/client") } create("gameTestServer") { type = "gameTestServer" } } }
        tasks.register("runMyData"){}"#,
        );
        let list = discover(&build, "neoforge", ":core", Path::new("."));
        assert_eq!(list.len(), 5);
        assert_eq!(list[0].task, ":core:runClient");
        assert!(!list[0].guessed);
        assert_eq!(
            list[0].game_dir.as_deref(),
            Some(Path::new("./runs/client"))
        );
        assert_eq!(list[1].mode, "oneshot");
        assert!(list[2].guessed);
        assert!(!list.iter().any(|t| t.task.contains("Configure")));
    }
    #[test]
    fn module_prefix_and_revision() {
        let dir = std::env::temp_dir().join(id("mcdev"));
        fs::create_dir_all(dir.join("modules/core/src/main")).unwrap();
        fs::write(dir.join("settings.gradle"), "include('modules:core')").unwrap();
        fs::write(
            dir.join("modules/core/build.gradle"),
            "plugins { id 'fabric-loom' }",
        )
        .unwrap();
        let p = scan(&dir).unwrap().remove(1);
        assert_eq!(p.resolve("client").unwrap().task, ":modules:core:runClient");
        let a = p.revision().unwrap();
        fs::write(p.root.join("src/Test.java"), "a").unwrap();
        assert_ne!(a, p.revision().unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }
}
