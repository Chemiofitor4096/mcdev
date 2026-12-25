use crate::{id, now, project::Project, supervisor::Launch};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub goal: String,
    pub items: Vec<Item>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub expect: String,
    #[serde(default)]
    pub how: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub note: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub launch_id: String,
    pub revision: String,
    pub bound_at: u64,
    pub submitted_at: Option<u64>,
    pub answers: Vec<Answer>,
    pub verdict: Option<String>,
    pub source: Option<String>,
    pub evidence: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<std::path::PathBuf>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub id: String,
    pub project_id: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub version: u32,
    pub state: String,
    pub revision: String,
    #[serde(flatten)]
    pub plan: Plan,
    pub launch_id: Option<String>,
    pub attempts: Vec<Attempt>,
    pub verdict: Option<String>,
}

fn field(text: &mut String, limit: usize, allow_empty: bool, name: &str) -> Result<()> {
    *text = text.trim().to_owned();
    ensure!(allow_empty || !text.is_empty(), "{name} 不能为空");
    ensure!(text.chars().count() <= limit, "{name} 超过 {limit} 字");
    Ok(())
}

impl Verification {
    pub fn create(p: &Project, mut plan: Plan, revision: String) -> Result<Self> {
        field(&mut plan.goal, 200, false, "验收目标")?;
        ensure!(
            (1..=8).contains(&plan.items.len()),
            "一份清单应包含 1 到 8 项"
        );
        let mut ids = HashSet::new();
        for item in &mut plan.items {
            field(&mut item.id, 64, false, "检查项 ID")?;
            ensure!(ids.insert(item.id.clone()), "重复的检查项 {}", item.id);
            field(&mut item.expect, 500, false, "预期结果")?;
            field(&mut item.how, 500, true, "操作步骤")?;
        }
        let ts = now();
        Ok(Self {
            id: id("v"),
            project_id: p.id.clone(),
            created_at: ts,
            updated_at: ts,
            version: 1,
            state: "pending".into(),
            revision,
            plan,
            launch_id: None,
            attempts: vec![],
            verdict: None,
        })
    }
    pub fn pending(&self) -> bool {
        matches!(self.state.as_str(), "pending" | "bound")
    }
    fn changed(&mut self) {
        self.updated_at = now();
        self.version += 1;
    }
    pub fn bind(&mut self, launch: &Launch) -> Result<()> {
        ensure!(self.pending(), "该验收已经结束");
        ensure!(launch.project_id == self.project_id, "工程不一致，拒绝绑定");
        ensure!(
            launch.target.kind == "client" && launch.active() && !launch.stop_requested,
            "只能绑定正在运行的客户端"
        );
        ensure!(
            launch.revision == self.revision,
            "源码版本不一致，请复核后重新安排验收"
        );
        if self.launch_id.as_deref() == Some(&launch.id) {
            return Ok(());
        }
        self.launch_id = Some(launch.id.clone());
        self.state = "bound".into();
        self.attempts.push(Attempt {
            launch_id: launch.id.clone(),
            revision: launch.revision.clone(),
            bound_at: now(),
            submitted_at: None,
            answers: vec![],
            verdict: None,
            source: None,
            evidence: vec![],
            attachments: vec![],
        });
        self.changed();
        Ok(())
    }
    pub fn submit(
        &mut self,
        mut answers: Vec<Answer>,
        source: &str,
        evidence: Vec<String>,
    ) -> Result<()> {
        ensure!(self.state == "bound", "提交前请先关联实际运行的客户端");
        ensure!(
            answers.len() == self.plan.items.len(),
            "请逐项选择通过、有问题或跳过"
        );
        let mut ids = HashSet::new();
        for a in &mut answers {
            ensure!(
                self.plan.items.iter().any(|s| s.id == a.id) && ids.insert(a.id.clone()),
                "未知或重复的检查项 {}",
                a.id
            );
            ensure!(
                matches!(a.status.as_str(), "pass" | "fail" | "skip"),
                "无效的检查结果"
            );
            field(&mut a.note, 500, true, "备注")?;
        }
        let verdict = if answers.iter().any(|a| a.status == "fail") {
            "failed"
        } else if answers.iter().any(|a| a.status == "skip") {
            "partial"
        } else {
            "passed"
        };
        let attempt = self.attempts.last_mut().context("没有可提交的验收轮次")?;
        attempt.submitted_at = Some(now());
        attempt.source = Some(source.into());
        attempt.verdict = Some(verdict.into());
        attempt.answers = answers;
        attempt.evidence = evidence;
        self.verdict = Some(verdict.into());
        self.state = "submitted".into();
        self.changed();
        Ok(())
    }
    pub fn requeue(&mut self, revision: String) {
        self.launch_id = None;
        self.revision = revision;
        self.verdict = None;
        self.state = "pending".into();
        self.changed();
    }
    pub fn archive(&mut self) -> Result<()> {
        ensure!(self.pending(), "验收已结束");
        self.state = "cancelled".into();
        self.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates() {
        let item = Item {
            id: "a".into(),
            expect: "yes".into(),
            how: String::new(),
        };
        for items in [vec![], vec![item.clone(), item.clone()], vec![item; 9]] {
            assert!(
                Verification::create(
                    &Project::default(),
                    Plan {
                        goal: "x".into(),
                        items
                    },
                    "r".into()
                )
                .is_err()
            );
        }
    }
}
