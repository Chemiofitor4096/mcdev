//! Parse incrementally so a late Gradle success line cannot erase earlier game failures.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::LazyLock,
};

static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[a-zA-Z]").unwrap());
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:--?|["'])?(?:[a-z._-]*?(?:access[_-]?token|client[_-]?token|session[_-]?token|refresh[_-]?token|api[_-]?key|password)|authorization|bearer)["']?(?:\s*[:=,]\s*|\s+)(?:bearer\s+)?["']?)[^\s"'\],;]+"#).unwrap()
});
static TOTAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d+) game tests? complete\b").unwrap());
static PASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)all (?:(\d+) )?required tests? passed").unwrap());
static FAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(\d+) (required |optional )?tests? failed\b").unwrap());
static GAME_EXIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)non-zero exit value (-?\d+)").unwrap());
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)([a-z0-9_.:-]+) failed at\b").unwrap());

pub fn decode(bytes: &[u8]) -> String {
    let line = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => encoding_rs::GBK
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    };
    sanitize(&line)
}
pub fn sanitize(line: &str) -> String {
    let plain = ANSI.replace_all(line, "");
    SECRET
        .replace_all(plain.trim_end_matches('\r'), "$1[redacted]")
        .to_string()
}
pub fn important(s: &str) -> bool {
    let text = s.to_ascii_lowercase();
    [
        "error",
        "exception",
        "failed",
        "fatal",
        "caused by",
        "no test functions",
        "failure:",
        "crash report",
        "no tests found",
    ]
    .iter()
    .any(|k| text.contains(k))
}

#[derive(Default, Debug)]
pub struct Parser {
    pub offset: u64,
    partial: Vec<u8>,
    pub ready: Option<String>,
    no_tests: bool,
    path_error: bool,
    build_failed: bool,
    required_pass: bool,
    crash: bool,
    total: Option<u32>,
    required: u32,
    optional: u32,
    game_exit: Option<i32>,
    failures: Vec<String>,
    evidence: Vec<String>,
    hints: Vec<String>,
    success: Option<String>,
    names: Vec<String>,
    count: u64,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conclusion {
    pub verdict: String,
    pub summary: String,
    pub evidence: Vec<String>,
    pub total: Option<u32>,
    pub failed_required: Option<u32>,
    pub failed_optional: Option<u32>,
    pub failed_names: Vec<String>,
    pub game_exit: Option<i32>,
    pub hints: Vec<String>,
}
fn unique(list: &mut Vec<String>, line: &str, limit: usize) {
    if list.len() >= limit {
        return;
    }
    let s: String = line.trim().chars().take(500).collect();
    if !list.contains(&s) {
        list.push(s)
    }
}
impl Parser {
    pub fn read(&mut self, path: &Path, kind: &str, finished: bool) -> io::Result<()> {
        let mut f = File::open(path)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = [0; 32768];
        let mut bytes = 0;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            self.offset += n as u64;
            bytes += n;
            for &b in &buf[..n] {
                if b == b'\n' || self.partial.len() >= 65536 {
                    self.line(kind, &decode(&self.partial));
                    self.partial.clear();
                }
                if b != b'\n' {
                    self.partial.push(b)
                }
            }
            if !finished && bytes >= 1024 * 1024 {
                break;
            }
        }
        if finished && !self.partial.is_empty() {
            self.line(kind, &decode(&self.partial));
            self.partial.clear()
        }
        Ok(())
    }

    pub fn line(&mut self, kind: &str, s: &str) {
        let l = s.to_ascii_lowercase();
        self.count += 1;
        if self.count == 1
            && matches!(
                l.trim().trim_end_matches(['.', '。']),
                "系统找不到指定的路径" | "the system cannot find the path specified"
            )
        {
            self.path_error = true;
            unique(&mut self.failures, s, 10);
        }
        if self.ready.is_none() {
            let ready = match kind {
                "client" => {
                    l.contains("mcdev:client_ready")
                        || l.contains("openal initialized")
                        || l.contains("sound engine started")
                        || l.contains("created:") && l.contains("textures/atlas/")
                }
                "server" => l.contains("done (") && l.contains("for help"),
                _ => false,
            };
            if ready {
                self.ready = Some(s.chars().take(400).collect())
            }
        }
        if l.contains("build successful") {
            self.success = Some(s.chars().take(400).collect())
        }
        if l.contains("build failed") || l.contains("failure: build failed") {
            self.build_failed = true
        }
        if [
            "a fatal error has been detected",
            "failed to start the minecraft server",
            "failed to bind to port",
            "crash report saved",
            "this crash report has been saved",
            "exception in thread \"main\"",
            "java.lang.assertionerror",
        ]
        .iter()
        .any(|key| l.contains(key))
        {
            self.crash = true
        }
        let mut key = false;
        if kind == "gametest" {
            if [
                "no test functions were given",
                "no tests found",
                "no game tests found",
                "no tests were found",
                "no tests to run",
                "no gametests found",
            ]
            .iter()
            .any(|key| l.contains(key))
            {
                self.no_tests = true;
                key = true;
            }
            if let Some(c) = TOTAL.captures(s) {
                self.total = c[1].parse().ok();
                key = true
            }
            if let Some(c) = PASS.captures(s) {
                self.required_pass = true;
                key = true;
                if self.total.is_none() {
                    self.total = c.get(1).and_then(|n| n.as_str().parse().ok())
                }
            }
            if let Some(c) = FAIL.captures(s) {
                let n = c[1].parse().unwrap_or_default();
                if c.get(2)
                    .is_some_and(|m| m.as_str().trim().eq_ignore_ascii_case("optional"))
                {
                    self.optional = self.optional.max(n)
                } else {
                    self.required = self.required.max(n)
                }
                key = true;
            }
            if let Some(c) = NAME.captures(s) {
                unique(&mut self.names, &c[1], 32);
                key = true;
                if l.contains("(optional)") {
                    self.optional = self.optional.max(1)
                } else {
                    self.required = self.required.max(1)
                }
            }
            if let Some(c) = GAME_EXIT.captures(s) {
                self.game_exit = c[1].parse().ok();
                key = true
            }
        }
        if key {
            unique(&mut self.evidence, s, 18)
        }
        if important(s) {
            unique(&mut self.failures, s, 10)
        }
        for (needle, hint) in [
            (
                "zip end header not found",
                "依赖缓存可能不完整，检查异常中指出的具体文件",
            ),
            (
                "unsupported class file",
                "核对 Gradle、构建 JDK 与字节码版本",
            ),
            ("requires java", "检查工程所需的 Java 版本与所选 JDK"),
            ("could not resolve", "检查仓库连接、依赖版本和离线模式"),
            ("failed to bind to port", "检查开发服务器端口占用"),
            ("no test functions", "检查测试注册、命名空间和运行配置"),
            ("no cached version", "检查离线缓存是否包含所需版本"),
            ("task '", "核对运行任务名和子模块路径"),
            ("outofmemoryerror", "检查游戏和 Gradle 的 JVM 内存设置"),
        ] {
            if l.contains(needle) {
                unique(&mut self.hints, hint, 4)
            }
        }
    }
    pub fn finish(&self, kind: &str, exit: Option<i32>, cancelled: bool) -> Conclusion {
        let test = kind == "gametest";
        let mut evidence = self.evidence.clone();
        let no_tests = test && (self.no_tests || self.total == Some(0));
        let (verdict, summary) = if cancelled {
            ("aborted", "已按请求停止".to_owned())
        } else if self.path_error && self.count == 1 {
            (
                "failed",
                "启动脚本找不到路径，请在工程设置中检查 JDK 和 JAVA_HOME".to_owned(),
            )
        } else if no_tests && self.required == 0 {
            ("no_tests", "未运行测试，检查测试注册与筛选配置".to_owned())
        } else if self.required > 0 {
            ("failed", format!("{} 项必测失败", self.required))
        } else if self.crash
            || self.build_failed
            || exit.is_some_and(|v| v != 0)
            || self.game_exit.is_some_and(|v| v != 0)
        {
            (
                "failed",
                format!(
                    "{}失败，Gradle 退出码 {}",
                    if test { "测试运行" } else { "运行" },
                    exit.map(|c| c.to_string()).unwrap_or_else(|| "未知".into())
                ),
            )
        } else if exit.is_none() || self.count == 0 {
            ("unknown", "缺少退出信息或日志".to_owned())
        } else if test && (!self.required_pass || self.total.is_none()) {
            ("unknown", "缺少完整 GameTest 结果，无法确认通过".to_owned())
        } else if test && self.optional > 0 {
            ("warning", format!("{} 项可选测试失败", self.optional))
        } else if test {
            (
                "passed",
                format!("{} 项测试通过", self.total.unwrap_or_default()),
            )
        } else if matches!(kind, "client" | "server" | "custom") {
            ("exited", "进程已退出，未对游戏体验作出判定".to_owned())
        } else if self.success.is_some() {
            ("passed", "Gradle 执行成功".to_owned())
        } else {
            ("unknown", "缺少明确的构建成功证据".to_owned())
        };
        if !matches!(verdict, "passed" | "exited") {
            for s in &self.failures {
                unique(&mut evidence, s, 24)
            }
        }
        if let Some(line) = &self.success {
            unique(&mut evidence, line, 25)
        }
        let counted =
            test && self.total.unwrap_or_default() > 0 && (self.required_pass || self.required > 0);
        Conclusion {
            verdict: verdict.into(),
            summary,
            evidence,
            total: if no_tests { Some(0) } else { self.total },
            failed_required: counted.then_some(self.required),
            failed_optional: counted.then_some(self.optional),
            game_exit: self.game_exit,
            failed_names: self.names.clone(),
            hints: self.hints.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub lines: Vec<String>,
    pub next_cursor: u64,
    pub has_more: bool,
}

pub fn page(
    path: &Path,
    cursor: Option<u64>,
    limit: usize,
    errors: bool,
    finished: bool,
) -> io::Result<LogPage> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let limit = limit.clamp(1, 500);
    let start = cursor
        .unwrap_or_else(|| len.saturating_sub(2 * 1024 * 1024))
        .min(len);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(2 * 1024 * 1024).read_to_end(&mut bytes)?;
    let mut next = start;
    let mut lines = std::collections::VecDeque::new();
    let mut nbytes = 0;
    let mut omit_first = start > 0 && cursor.is_none();
    for block in bytes.split_inclusive(|b| *b == b'\n') {
        if block.last() != Some(&b'\n') && !finished && block.len() < 65536 {
            break;
        }
        let trimmed = block.strip_suffix(b"\n").unwrap_or(block);
        let s = decode(&trimmed[..trimmed.len().min(8192)]);
        if !omit_first && (!errors || important(&s)) {
            if cursor.is_some() && (lines.len() >= limit || nbytes + s.len() > 512 * 1024) {
                break;
            }
            nbytes += s.len();
            lines.push_back(s);
            while lines.len() > limit || nbytes > 512 * 1024 {
                if let Some(first) = lines.pop_front() {
                    nbytes -= first.len()
                }
            }
        }
        next += block.len() as u64;
        omit_first = false;
    }
    Ok(LogPage {
        lines: lines.into_iter().collect(),
        next_cursor: next,
        has_more: next < len,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapper_path_error_overrides_false_success() {
        for line in [
            "系统找不到指定的路径。",
            "The system cannot find the path specified.",
        ] {
            let mut parser = Parser::default();
            parser.line("client", line);
            let result = parser.finish("client", Some(0), false);
            assert_eq!(result.verdict, "failed");
            assert!(result.evidence.contains(&line.to_owned()));
        }
    }
    #[test]
    fn replays() {
        let runs: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/gametest.json")).unwrap();
        for run in runs {
            let mut p = Parser::default();
            for l in run["log"].as_array().unwrap() {
                p.line("gametest", l.as_str().unwrap());
            }
            let v = p.finish(
                "gametest",
                Some(run["exit"].as_i64().unwrap() as i32),
                false,
            );
            assert_eq!(v.verdict, run["expected"].as_str().unwrap());
            if v.verdict == "failed" {
                assert_eq!(v.game_exit, Some(2));
                assert_eq!(v.failed_names.len(), 2)
            }
        }
    }
    #[test]
    fn build_only_is_not_a_test() {
        let mut p = Parser::default();
        p.line("gametest", "BUILD SUCCESSFUL in 1s");
        assert_eq!(p.finish("gametest", Some(0), false).verdict, "unknown");
        assert_eq!(p.finish("build", Some(0), false).verdict, "passed");
        assert_eq!(p.finish("build", Some(0), true).verdict, "aborted");
    }
    #[test]
    fn redacts() {
        for s in [
            "--accessToken, SECRET",
            "Authorization: Bearer SECRET",
            "-Dapi_key=SECRET",
            r#"{"password":"SECRET"}"#,
        ] {
            assert!(!sanitize(s).contains("SECRET"), "{s}")
        }
        assert_eq!(decode(&[0xd6, 0xd0, 0xce, 0xc4]), "中文")
    }
}
