import { useState, useEffect } from 'react';
import {
  Play,
  Focus,
  Square,
  ChevronDown,
  ArrowRight,
  ClipboardCheck,
  Terminal,
  Hand,
  RotateCcw,
  PowerOff,
  FileText,
  CopyCheck,
} from 'lucide-react';
import {
  kindName,
  activeOf,
  stateOf,
  stamp,
  statusName,
  tone,
  rpc,
  short,
  isPending,
  argsFor,
  severity,
  type Act,
  type Project,
  type Launch,
  type Snapshot,
  type Verification,
  type LogPage,
} from './model';
import { Badge, Time, type Dialog } from './common';
import { Landscape } from './Landscape';

type Props = {
  p: Project;
  data: Snapshot;
  act: Act;
  busy: boolean;
  log: (l: Launch) => void;
  review: (v: Verification) => void;
  confirm: (dialog: Dialog) => void;
  settings: () => void;
};
export function Run({ p, data, act, busy, log, review, confirm, settings }: Props) {
  const active = activeOf(data, p),
    recent = data.recent[p.id],
    last = active || recent;
  const pending = data.verifications.filter((v) => v.projectId === p.id && isPending(v));
  const [target, setTarget] = useState(() => localStorage.getItem('mcdev-target-' + p.id));
  const selected = p.targets.find((t) => t.task === target) ?? p.targets[0];
  const [tail, setTail] = useState<string[]>([]);
  const [revision, setRevision] = useState('');
  const [restart, setRestart] = useState<Launch>();
  useEffect(() => {
    if (!active) return;
    let disposed = false;
    const refresh = () =>
      rpc<LogPage>('logs', { ...argsFor(p, active), limit: 12 })
        .then((page) => {
          if (!disposed) setTail(page.lines.filter((x) => x.trim() !== '').slice(-4));
        })
        .catch(() => {});
    refresh();
    const t = setInterval(refresh, 1400);
    return () => {
      disposed = true;
      clearInterval(t);
    };
  }, [active?.id, p.id]);
  useEffect(() => {
    let disposed = false;
    const load = () =>
      rpc<{ revision: string }>('revision', argsFor(p))
        .then((v) => {
          if (!disposed) setRevision(v.revision);
        })
        .catch(() => {});
    if (last) load();
    window.addEventListener('focus', load);
    return () => {
      disposed = true;
      window.removeEventListener('focus', load);
    };
  }, [last?.id, p.id]);
  useEffect(() => {
    if (restart && !active && !busy) {
      setRestart(undefined);
      if (last?.id === restart.id && last.state === 'exited')
        act(async () => {
          await rpc('launch', { projectId: p.id, target: restart.target.task });
        });
    }
  }, [active?.id, restart, busy, last?.id]);
  function stop(force: boolean, restartAfter = false) {
    if (!active) return;
    const call = () =>
      act(async () => {
        await rpc('stop', { ...argsFor(p, active), force });
        setRestart(restartAfter ? active : undefined);
      });
    if (force)
      confirm({
        title: '强制终止本轮进程？',
        description: '游戏可能来不及保存存档。此操作只终止 ' + short(active.id) + ' 对应的进程组。',
        label: '确认强停',
        danger: true,
        onConfirm: call,
      });
    else call();
  }
  function launch() {
    if (!selected) return;
    const start = () =>
      act(async () => {
        await rpc('launch', { projectId: p.id, target: selected.task });
      });
    if (!localStorage.getItem('trusted-' + p.id))
      confirm({
        title: '运行此工程的 Gradle 脚本？',
        description:
          p.gradleRoot + ' 中的 Wrapper 和构建脚本会以当前用户身份执行。请确认你信任这个工程。',
        label: '信任并启动',
        onConfirm: () => {
          localStorage.setItem('trusted-' + p.id, 'yes');
          start();
        },
      });
    else start();
  }
  const state = stateOf(active);
  const caption = active ? kindName(active.target.kind) + statusName(state) : '准备就绪';
  const changed = revision && last && revision !== last.revision;
  return (
    <div className="stack">
      <section className="panorama">
        <Landscape live={!!active} />
        <div className="sceneContent">
          <span className={'runDot ' + tone(state)}>
            <i />
            {active ? '正在托管' : '当前空闲'}
          </span>
          <h1>{!p.wrapper ? '缺少 Wrapper' : caption}</h1>
          {active ? (
            <Time start={active.startedAt} end={null} />
          ) : (
            <small>{p.offline ? '离线构建' : 'Gradle ' + (p.gradle ?? 'Wrapper')}</small>
          )}
        </div>
      </section>
      {changed && (
        <div className="notice">
          工程源码已变化，{active ? '本轮客户端' : '上次记录'}对应较早的版本。
        </div>
      )}
      {!active ? (
        <div className="stack smallGap">
          <div className="row between">
            <label htmlFor="target">运行目标</label>
            <button className="link sub" onClick={settings}>
              环境设置
              <ArrowRight />
            </button>
          </div>
          <div className="row controls">
            <div className="selectBox">
              <select
                id="target"
                value={selected?.task ?? ''}
                onChange={(e) => {
                  setTarget(e.target.value);
                  localStorage.setItem('mcdev-target-' + p.id, e.target.value);
                }}
              >
                {p.targets.map((t) => (
                  <option value={t.task} key={t.task}>
                    {t.task.replace(/^:/, '')}
                    {t.guessed ? '（未验证）' : ''}
                  </option>
                ))}
              </select>
              <ChevronDown />
            </div>
            <button
              className="primary launch"
              disabled={!selected || !p.wrapper || busy}
              onClick={launch}
            >
              <Play fill="currentColor" />
              {selected?.kind === 'client'
                ? '启动客户端'
                : selected?.kind === 'server'
                  ? '启动服务端'
                  : selected?.kind === 'build'
                    ? '构建工程'
                    : selected?.kind === 'gametest'
                      ? '运行测试'
                      : '运行任务'}
            </button>
          </div>
          {!p.wrapper && (
            <p className="muted">请检查 Gradle 根目录下是否存在项目自带的启动脚本。</p>
          )}
          {selected?.guessed && <p className="muted">根据工程惯例推测，当前尚未验证这项任务。</p>}
        </div>
      ) : (
        <div className="stack smallGap">
          <div className="row between">
            <code className="ellip">{active.target.task}</code>
            <small>{short(active.id)}</small>
          </div>
          <div className="row controls actions">
            {active.target.kind === 'client' && (
              <button
                className="primary grow"
                disabled={busy}
                onClick={() =>
                  act(async () => {
                    await rpc('focus', argsFor(p, active));
                  })
                }
              >
                <Focus />
                切回游戏
              </button>
            )}
            {['client', 'server'].includes(active.target.kind) && (
              <>
                <button
                  className="outline grow"
                  disabled={busy || active.stopRequested}
                  onClick={() => stop(false)}
                >
                  <Square />
                  停止
                </button>
                <button
                  className="outline"
                  disabled={busy || active.stopRequested}
                  onClick={() => stop(false, true)}
                >
                  <RotateCcw />
                  重启
                </button>
              </>
            )}
            <button
              className="outline red"
              disabled={busy}
              title="强制终止本轮进程组"
              onClick={() => stop(true)}
            >
              <PowerOff />
              {active.target.mode === 'oneshot' ? '强制停止' : ''}
            </button>
          </div>
          {restart && <p className="muted">保持在此页，退出完成后重新启动。</p>}
          {active.target.kind === 'client' && (
            <div className="row between small">
              <button
                className="link"
                disabled={busy}
                onClick={() =>
                  act(async () => {
                    await rpc('control', { ...argsFor(p, active), human: !active.humanControl });
                  })
                }
              >
                <Hand />
                {active.humanControl ? '交回控制权' : '真人接管'}
              </button>
              <small>{active.humanControl ? '已禁止 CLI 停止此游戏' : '可由 CLI 停止'}</small>
            </div>
          )}
        </div>
      )}
      {pending.length > 0 && (
        <div className="stack smallGap">
          <div className="row between">
            <h3>待办验收</h3>
            <small>{pending.length} 份清单</small>
          </div>
          <button className="pendingRow" onClick={() => review(pending[0])}>
            <ClipboardCheck />
            <span className="grow ellip">{pending[0].goal}</span>
            <small>{pending[0].items.length} 项</small>
            <ArrowRight />
          </button>
        </div>
      )}
      <section className="stack smallGap">
        <div className="row between">
          <h3>{active ? '实时日志' : '上次运行'}</h3>
          {last && (
            <button className="link sub" onClick={() => log(last)}>
              <FileText />
              查看日志
            </button>
          )}
        </div>
        {active ? (
          <pre className="output mini">
            {tail.length
              ? tail.map((line, i) => (
                  <span key={i} className={severity(line)}>
                    {line}
                  </span>
                ))
              : '正在等待 Gradle 输出…'}
          </pre>
        ) : last ? (
          <button className="recent" onClick={() => log(last)}>
            <div className="row between">
              <b className="ellip">{last.target.task}</b>
              <Badge state={stateOf(last)} />
            </div>
            <p>{last.conclusion?.summary ?? statusName(last.state)}</p>
            <div className="row between">
              <small>{stamp(last.startedAt)}</small>
              <Time start={last.startedAt} end={last.endedAt} />
            </div>
          </button>
        ) : (
          <div className="placeholder">
            <Terminal />
            首次启动后，这里会保留日志和运行结论。
          </div>
        )}
      </section>
      {last?.conclusion?.hints?.length ? (
        <div className="notice">{last.conclusion.hints[0]}</div>
      ) : null}
      {pending.length === 0 && !active && (
        <p className="help">
          <CopyCheck />
          AI 可以用 <code>mcdev verify create</code> 向你提交验收清单。
        </p>
      )}
    </div>
  );
}
