use mcdev_core::{
    id,
    project::{Project, Target},
    supervisor::Launch,
    verify::{Answer, Item, Plan, Verification},
};
use std::fs;
fn example() -> (Project, Launch, Verification) {
    let p = Project {
        id: "p-one".into(),
        ..Default::default()
    };
    let target = Target {
        task: ":runClient".into(),
        kind: "client".into(),
        mode: "daemon".into(),
        guessed: false,
        source: "test".into(),
        game_dir: None,
    };
    let run = Launch::new(&p, target, "commit-a".into(), false);
    let v = Verification::create(
        &p,
        Plan {
            goal: "test".into(),
            items: vec![Item {
                id: "a".into(),
                how: "".into(),
                expect: "true".into(),
            }],
        },
        "commit-a".into(),
    )
    .unwrap();
    (p, run, v)
}
fn answer(status: &str) -> Vec<Answer> {
    vec![Answer {
        id: "a".into(),
        status: status.into(),
        note: "sample".into(),
    }]
}
#[test]
fn explicit_binding_checks_revision_project_kind_and_lifecycle() {
    let (_, l, mut v) = example();
    for i in 0..5 {
        let mut next = l.clone();
        match i {
            0 => next.project_id = "other".into(),
            1 => next.revision = "other".into(),
            2 => next.target.kind = "server".into(),
            3 => next.ended_at = Some(123),
            _ => next.stop_requested = true,
        }
        assert!(v.bind(&next).is_err())
    }
    assert_eq!(v.state, "pending");
    assert!(v.attempts.is_empty());
    v.bind(&l).unwrap();
    v.bind(&l).unwrap();
    assert_eq!(v.attempts.len(), 1);
}
#[test]
fn skipped_is_not_a_pass_and_submissions_are_immutable() {
    let (_, l, mut v) = example();
    assert!(v.submit(answer("pass"), "desktop", vec![]).is_err());
    v.bind(&l).unwrap();
    assert!(v.submit(vec![], "desktop", vec![]).is_err());
    assert!(v.submit(answer("other"), "desktop", vec![]).is_err());
    v.submit(answer("skip"), "desktop", vec![]).unwrap();
    assert_eq!(v.verdict.as_deref(), Some("partial"));
    assert!(v.submit(answer("pass"), "desktop", vec![]).is_err());
    v.requeue("new-version".into());
    assert_eq!(v.attempts.len(), 1);
    assert_eq!(v.attempts[0].answers[0].status, "skip");
    assert!(v.bind(&l).is_err());
}
#[test]
fn archived_log_survives_overwrite() {
    let t = std::env::temp_dir().join(id("mcdev-archive"));
    let (_, mut l, _) = example();
    fs::create_dir_all(t.join("run/logs")).unwrap();
    l.root = dunce::canonicalize(&t).unwrap();
    l.started_at = 0;
    let path = t.join("run/logs/latest.log");
    fs::write(&path, "first").unwrap();
    let artifacts = l.archive_artifacts(&t.join("archive"));
    fs::write(&path, "second").unwrap();
    assert_eq!(fs::read_to_string(&artifacts[0]).unwrap(), "first");
    fs::remove_dir_all(&t).unwrap();
}
