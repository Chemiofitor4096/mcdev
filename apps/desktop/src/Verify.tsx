import { useState, useEffect } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  Check,
  ClipboardCheck,
  ClipboardList,
  Inbox,
  History,
  FileImage,
  Play,
  RotateCcw,
  SkipForward,
  X,
  MessageSquare,
} from 'lucide-react';
import {
  rpc,
  pickImage,
  stamp,
  short,
  statusName,
  argsFor,
  isPending,
  fileName,
  activeOf,
  type Snapshot,
  type Answer,
  type Act,
  type Project,
  type Launch,
  type Verification,
} from './model';
import { Badge, CopyBtn, type Dialog } from './common';

type Props = {
  data: Snapshot;
  project: Project;
  localOnly: boolean;
  selected?: Verification;
  choose: (v?: Verification) => void;
  log: (l: Launch) => void;
  act: Act;
  busy: boolean;
  confirm: (d: Dialog) => void;
};
export default function Verify(props: Props) {
  const { selected, data, choose } = props;
  const [done, setDone] = useState(false);
  const queue = data.verifications.filter(
    (v) => isPending(v) !== done && (!props.localOnly || v.projectId === props.project.id),
  );
  if (selected)
    return <Detail {...props} key={selected.id + '-' + selected.version} v={selected} />;
  return (
    <div className="stack">
      <div className="row between inboxTitle">
        <h2 className="row">
          <ClipboardCheck />
          {done ? '验收记录' : '待验收'} <small>{queue.length}</small>
        </h2>
        <button className="link sub" onClick={() => setDone(!done)}>
          {done ? <Inbox /> : <History />}
          {done ? '查看待办' : '验收记录'}
        </button>
      </div>
      {queue.length ? (
        <div className="lines">
          {queue.map((v) => {
            const project = data.projects.find((p) => p.id === v.projectId);
            return (
              <button key={v.id} className="entry" disabled={!project} onClick={() => choose(v)}>
                <div className="row between">
                  <span className="muted ellip">{project?.name ?? '已移除的工程'}</span>
                  <Badge state={v.verdict ?? v.state} />
                </div>
                <b>{v.goal}</b>
                <div className="row">
                  <small>
                    {v.items.length} 项 · {stamp(v.updatedAt)}
                  </small>
                  <ArrowRight className="right" />
                </div>
              </button>
            );
          })}
        </div>
      ) : (
        <div className="quietInbox">
          <Inbox />
          <b>{done ? '暂无验收记录' : '暂无待验收任务'}</b>
          <p>{done ? '提交后的反馈会保存在这里。' : 'Agent 提交清单后，在这里逐项检查。'}</p>
          {!done && (
            <div className="row">
              创建清单命令{' '}
              <CopyBtn label="复制创建命令" value="mcdev verify create --file plan.json" />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

type Draft = { answers: Answer[]; images: string[] };
function readDraft(key: string, plan: Verification): Draft {
  try {
    const cached = JSON.parse(localStorage.getItem(key) ?? 'null');
    if (cached?.answers?.length === plan.items.length) return cached;
  } catch {}
  return { answers: plan.items.map((i) => ({ id: i.id, status: '', note: '' })), images: [] };
}

function Detail({
  data,
  project: p,
  v,
  act,
  busy,
  choose,
  confirm,
  log,
}: Props & { v: Verification }) {
  const storage = 'review-' + v.id + '-' + v.version;
  const [draft, setDraft] = useState(() => readDraft(storage, v));
  const [launch, setLaunch] = useState<Launch | null>(null);
  const [revision, setRevision] = useState('');
  const [agreed, setAgreed] = useState(false);
  const active = activeOf(data, p),
    current = active?.id === v.launchId ? active : launch;
  const [target, selectTarget] = useState(() => p.targets.find((t) => t.kind === 'client')?.task);
  const { answers, images } = draft;
  const completed = answers.filter((a) => a.status !== '').length;
  const bound = v.state === 'bound';
  const peers = data.verifications.filter(
    (x) =>
      x.projectId === v.projectId &&
      x.revision === v.revision &&
      x.id !== v.id &&
      x.state === 'pending',
  );
  const next = data.verifications.find(
    (x) => x.id !== v.id && isPending(x) && x.launchId === v.launchId,
  );
  const refreshKey = active?.id;
  const changed = !!revision && revision !== v.revision;
  useEffect(() => {
    let cancelled = false;
    if (v.launchId)
      rpc<Launch>('status', { projectId: v.projectId, launchId: v.launchId })
        .then((l) => {
          if (!cancelled) setLaunch(l);
        })
        .catch(() => {});
    rpc<{ revision: string }>('revision', { projectId: v.projectId })
      .then((r) => {
        if (!cancelled) setRevision(r.revision);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [v.id, v.launchId, refreshKey]);
  function update(partial: Partial<Draft>) {
    const d = { ...draft, ...partial };
    setDraft(d);
    localStorage.setItem(storage, JSON.stringify(d));
  }
  function answer(index: number, change: Partial<Answer>) {
    update({ answers: answers.map((a, i) => (i === index ? { ...a, ...change } : a)) });
  }
  const start = (batch: boolean) => {
    const go = () =>
      act(async () => {
        await rpc('verify.start', {
          projectId: v.projectId,
          id: v.id,
          version: v.version,
          batch,
          target,
        });
      });
    if (!active && !localStorage.getItem('trusted-' + p.id)) {
      confirm({
        title: '启动此工程的客户端？',
        description: '请确认你信任此工程的 Gradle Wrapper 和构建脚本。\n' + p.gradleRoot,
        label: '信任并启动',
        onConfirm: () => {
          localStorage.setItem('trusted-' + p.id, 'yes');
          go();
        },
      });
    } else go();
  };
  function modify(op: 'requeue' | 'cancel') {
    confirm({
      title: op === 'requeue' ? '为当前源码安排新一轮验收？' : '取消这份验收？',
      description:
        op === 'requeue'
          ? '已提交的反馈会保留。新一轮将使用当前工程的源码版本，未提交的草稿不会带入。'
          : '取消只结束清单，不会关闭游戏。',
      label: op === 'requeue' ? '重新安排' : '取消验收',
      danger: op === 'cancel',
      onConfirm: () =>
        act(async () => {
          await rpc('verify.' + op, { projectId: v.projectId, id: v.id, version: v.version });
          localStorage.removeItem(storage);
        }),
    });
  }
  function submit() {
    act(async () => {
      await rpc('verify.submit', {
        projectId: v.projectId,
        id: v.id,
        version: v.version,
        answers,
        confirmPlayed: agreed,
        attachments: images,
      });
      localStorage.removeItem(storage);
    });
  }
  const done = !isPending(v);
  const canStart = !done && !changed && (!bound || !active || active.id !== v.launchId);
  const isLive = active?.id === v.launchId;
  const canSubmit = completed === v.items.length && (!!current?.readyAt || agreed);
  return (
    <div className="stack review">
      <div className="row between">
        <button className="link" onClick={() => choose()}>
          <ArrowLeft />
          全部清单
        </button>
        <Badge state={v.verdict ?? v.state} />
      </div>
      <div>
        <h2>{v.goal}</h2>
        <p className="muted">
          {p.name} · {v.items.length} 项 · 源码 {short(v.revision)}
        </p>
      </div>
      {changed && isPending(v) && (
        <div className="notice">
          源码已经变更。
          {bound ? '仍可评价原实例，或重新安排当前版本。' : '请复核清单后重新安排当前版本。'}
        </div>
      )}
      {bound && (
        <div className="row between linkBox">
          <span>
            {isLive ? statusName(active?.state ?? 'starting') : '已绑定'} ·{' '}
            {short(v.launchId ?? '')}
          </span>
          {current && (
            <button className="link" onClick={() => log(current)}>
              查看本轮日志
              <ArrowRight />
            </button>
          )}
        </div>
      )}
      {canStart && (
        <div className="stack smallGap">
          {!active && p.targets.filter((t) => t.kind === 'client').length > 1 && (
            <select value={target} onChange={(e) => selectTarget(e.target.value)}>
              {p.targets
                .filter((t) => t.kind === 'client')
                .map((t) => (
                  <option key={t.task}>{t.task}</option>
                ))}
            </select>
          )}
          <button
            className="primary"
            disabled={!target || busy || (!!active && active.target.kind !== 'client')}
            onClick={() => start(false)}
          >
            <Play fill="currentColor" />
            {active ? '使用本次客户端验收' : bound ? '重新启动并验收' : '启动游戏并验收'}
          </button>
          {!!peers.length && (
            <button
              className="outline"
              disabled={busy || !target || (!!active && active.target.kind !== 'client')}
              onClick={() => start(true)}
            >
              <ClipboardList />
              一并验收同版本的 {peers.length + 1} 份清单
            </button>
          )}
          {!target && <p className="notice">未发现客户端运行目标，请检查构建配置。</p>}
          {active && active.target.kind !== 'client' && (
            <p className="notice">请等当前任务结束后再启动客户端。</p>
          )}
        </div>
      )}
      {bound && active && isLive && !active.humanControl && (
        <button
          className="outline"
          onClick={() =>
            act(async () => {
              await rpc('control', { ...argsFor(p, active), human: true });
            })
          }
        >
          接管游戏，阻止 CLI 停止
        </button>
      )}
      {bound && (
        <div>
          <div className="row between">
            <b>逐项确认</b>
            <small>
              已检查 {completed} / {v.items.length}
            </small>
          </div>
          <progress value={completed} max={v.items.length} />
        </div>
      )}
      {!done && (
        <div className="lines items">
          {v.items.map((item, i) => (
            <section key={item.id}>
              <b>
                {i + 1}. {item.expect}
              </b>
              {!!item.how && <p className="muted">{item.how}</p>}
              {bound && (
                <>
                  <div className="options">
                    {(
                      [
                        ['pass', '通过', Check],
                        ['fail', '有问题', X],
                        ['skip', '跳过', SkipForward],
                      ] as const
                    ).map(([id, title, Icon]) => (
                      <button
                        key={id}
                        className={id}
                        aria-pressed={answers[i].status === id}
                        onClick={() => answer(i, { status: id })}
                      >
                        <Icon />
                        {title}
                      </button>
                    ))}
                  </div>
                  <textarea
                    rows={answers[i].status === 'fail' ? 3 : 1}
                    maxLength={500}
                    placeholder={
                      answers[i].status === 'fail' ? '请描述复现步骤或实际表现' : '补充备注（可选）'
                    }
                    aria-label={item.id + ' 备注'}
                    value={answers[i].note}
                    onChange={(e) => answer(i, { note: e.target.value })}
                  />
                </>
              )}
            </section>
          ))}
        </div>
      )}
      {bound && (
        <>
          {images.map((path, i) => (
            <div className="row" key={path}>
              <FileImage />
              <small className="ellip">{fileName(path)}</small>
              <button
                className="icon right"
                aria-label="移除截图"
                onClick={() => update({ images: images.filter((_, j) => j !== i) })}
              >
                <X />
              </button>
            </div>
          ))}
          <div className="row between">
            <button
              className="link"
              disabled={busy || images.length >= 4}
              onClick={() =>
                act(async () => {
                  const image = await pickImage();
                  if (image && !images.includes(image)) update({ images: [...images, image] });
                })
              }
            >
              <FileImage />
              附加截图
            </button>
            <small>最多 4 张 · 16 MB / 张</small>
          </div>
          {!current?.readyAt && (
            <label className="row check">
              <input
                type="checkbox"
                checked={agreed}
                onChange={(e) => setAgreed(e.target.checked)}
              />
              未检测到就绪信号，我确认已体验这一实例
            </label>
          )}
          <button className="primary" disabled={!canSubmit || busy} onClick={submit}>
            <MessageSquare />
            提交验收反馈
          </button>
          {next && (
            <button className="link" onClick={() => choose(next)}>
              切换到同一局的下一份清单
              <ArrowRight />
            </button>
          )}
        </>
      )}
      {[...v.attempts]
        .reverse()
        .filter((a) => !!a.submittedAt)
        .map((a, i) => (
          <section className="stack smallGap record" key={a.boundAt}>
            <div className="row between">
              <b>反馈记录</b>
              <Badge state={a.verdict ?? 'unknown'} />
            </div>
            <small>
              {stamp(a.submittedAt!)} · {a.source === 'desktop' ? '桌面提交' : '代为记录'} ·{' '}
              {short(a.revision)}
            </small>
            {a.answers.map((ans) => (
              <div key={ans.id}>
                <p>
                  <b>
                    {ans.status === 'pass' ? '通过' : ans.status === 'fail' ? '有问题' : '跳过'}
                  </b>{' '}
                  · {v.items.find((x) => x.id === ans.id)?.expect}
                </p>
                {ans.note && <p className="muted">{ans.note}</p>}
              </div>
            ))}
            {a.attachments?.map((path) => (
              <div key={path} className="row">
                <FileImage />
                <small className="ellip" title={path}>
                  {fileName(path)}
                </small>
                <CopyBtn label="复制截图路径" value={path} />
              </div>
            ))}
            {!!a.evidence.length && (
              <details>
                <summary>提交时的日志</summary>
                <pre className="output">{a.evidence.join('\n')}</pre>
              </details>
            )}
            {i === 0 && next && (
              <button className="primary" onClick={() => choose(next)}>
                继续下一份验收
                <ArrowRight />
              </button>
            )}
          </section>
        ))}
      <div className="row between">
        <button className="link sub" disabled={busy} onClick={() => modify('requeue')}>
          <RotateCcw />
          重新安排
        </button>
        {isPending(v) && (
          <button className="link red" disabled={busy} onClick={() => modify('cancel')}>
            取消验收
          </button>
        )}
      </div>
    </div>
  );
}
