import { useState, useRef, useEffect } from 'react';
import {
  ArrowLeft,
  ChevronRight,
  Terminal,
  Clock3,
  RefreshCw,
  Folder,
  Trash2,
  Search,
  ArrowDownToLine,
} from 'lucide-react';
import {
  rpc,
  mcpConfig,
  short,
  stamp,
  kindName,
  stateOf,
  mergePage,
  activeOf,
  severity,
  argsFor,
  type Act,
  type Project,
  type Launch,
  type LogPage,
  type Snapshot,
  type Jdk,
} from './model';
import { Badge, Empty, Time, CopyBtn, type Dialog } from './common';

export function Logs({
  p,
  launchId,
  data,
  back,
}: {
  p: Project;
  launchId?: string;
  data: Snapshot;
  back?: () => void;
}) {
  const [page, setPage] = useState<LogPage>();
  const [filter, setFilter] = useState('all');
  const [query, setQuery] = useState('');
  const [follow, setFollow] = useState(true);
  const [error, setError] = useState('');
  const [instance, setInstance] = useState<Launch>();
  const active = activeOf(data, p);
  const id = launchId ?? active?.id ?? data.recent[p.id]?.id;
  const output = useRef<HTMLPreElement>(null);
  useEffect(() => {
    setPage(undefined);
    setInstance(undefined);
    setError('');
    setFollow(true);
    if (!id) return;
    let cancelled = false,
      handle = 0,
      cursor: number | undefined;
    const update = async () => {
      try {
        const result = await rpc<LogPage>('logs', {
          projectId: p.id,
          launchId: id,
          limit: 200,
          cursor,
          errors: filter === 'errors',
        });
        if (cancelled) return;
        cursor = result.nextCursor;
        setPage((prev) => ({ ...result, lines: mergePage(prev?.lines ?? [], result) }));
        setError('');
        if (!result.conclusion)
          handle = window.setTimeout(update, result.hasMore && result.lines.length ? 100 : 950);
        else if (result.hasMore) handle = window.setTimeout(update, 80);
        else {
          const launch = await rpc<Launch>('status', { projectId: p.id, launchId: id });
          if (!cancelled) setInstance(launch);
        }
      } catch (e) {
        if (!cancelled) setError(String(e));
      }
    };
    update();
    return () => {
      cancelled = true;
      clearTimeout(handle);
    };
  }, [p.id, id, filter]);
  useEffect(() => {
    if (follow && output.current) output.current.scrollTop = output.current.scrollHeight;
  }, [follow, page]);
  const lines =
    page?.lines
      .filter((l) => l.toLowerCase().includes(query.toLowerCase()))
      .filter((l) => filter !== 'warnings' || ['danger', 'caution'].includes(severity(l))) ?? [];
  const report = page?.conclusion;
  if (!id)
    return (
      <Empty icon={<Terminal />} title="还没有运行日志">
        <p>启动任务后，可以在这里跟踪输出。</p>
      </Empty>
    );
  return (
    <div className="stack logview">
      <div className="row between">
        {back && (
          <button className="icon" aria-label="返回" onClick={back}>
            <ArrowLeft />
          </button>
        )}
        <h3 className="ellip grow">{instance?.target.task ?? active?.target.task ?? '本轮日志'}</h3>
        <code>{short(id)}</code>
        <CopyBtn value={id} label="复制运行编号" />
        <Badge state={report?.verdict ?? page?.state ?? 'starting'} />
      </div>
      <div className="row tools">
        <label className="search">
          <Search />
          <input
            value={query}
            placeholder="在当前日志中查找"
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <select value={filter} aria-label="日志级别" onChange={(e) => setFilter(e.target.value)}>
          <option value="all">全部</option>
          <option value="warnings">警告及错误</option>
          <option value="errors">仅错误</option>
        </select>
        <button
          className={'icon ' + (follow ? 'on' : '')}
          title="跟随末尾"
          aria-label="跟随末尾"
          aria-pressed={follow}
          onClick={() => setFollow(!follow)}
        >
          <ArrowDownToLine />
        </button>
      </div>
      {error && <div className="notice">{error}</div>}
      <pre
        className="output full"
        ref={output}
        onWheel={(e) => {
          if (e.deltaY < 0) setFollow(false);
        }}
      >
        {lines.length
          ? lines.map((line, i) => (
              <span key={i} className={severity(line)}>
                {line || ' '}
              </span>
            ))
          : page?.conclusion
            ? '没有符合条件的日志'
            : '等待本轮输出…'}
      </pre>
      <div className="row between">
        <small>当前显示 {lines.length} 行 · 最多保留 450 行</small>
        <CopyBtn value={lines.join('\n')} label="复制显示的日志" />
      </div>
      {report && (
        <div className="report stack smallGap">
          <b>{report.summary}</b>
          {instance && (
            <small>
              Gradle 退出码 {instance.gradleExit ?? '未知'}
              {report.gameExit != null ? ' · 游戏退出码 ' + report.gameExit : ''} · 源码{' '}
              {short(instance.revision)}
            </small>
          )}
          {report.hints.map((h) => (
            <p key={h} className="notice">
              {h}
            </p>
          ))}
          {!!report.evidence.length && (
            <details>
              <summary>判定依据</summary>
              <pre className="output">{report.evidence.join('\n')}</pre>
            </details>
          )}
          {!!instance?.artifacts.length && (
            <details>
              <summary>关联文件 · {instance.artifacts.length}</summary>
              {instance.artifacts.map((path) => (
                <div key={path} className="row">
                  <code title={path} className="grow ellip">
                    {path.split(/[\\/]/).slice(-2).join('/')}
                  </code>
                  <CopyBtn value={path} label="复制文件路径" />
                </div>
              ))}
            </details>
          )}
        </div>
      )}
    </div>
  );
}

export function History({ p, log, last }: { p: Project; log: (l: Launch) => void; last?: Launch }) {
  const [list, set] = useState<Launch[]>([]);
  const [error, setError] = useState('');
  useEffect(() => {
    let cancelled = false;
    rpc<Launch[]>('history', { projectId: p.id, limit: 100 })
      .then((values) => {
        if (!cancelled) set(values);
      })
      .catch((e) => setError(String(e)));
    return () => {
      cancelled = true;
    };
  }, [p.id, last?.id, last?.state]);
  if (error) return <div className="notice">{error}</div>;
  return (
    <div className="stack">
      <div className="row between">
        <h2>运行历史</h2>
        <small>最近 {list.length} 次</small>
      </div>
      {list.length ? (
        <div className="lines">
          {list.map((l) => (
            <button key={l.id} className="entry" onClick={() => log(l)}>
              <div className="row between">
                <b className="ellip">
                  {kindName(l.target.kind)} · {l.target.task}
                </b>
                <Badge state={stateOf(l)} />
              </div>
              {l.conclusion && <p>{l.conclusion.summary}</p>}
              <div className="row">
                <small>{stamp(l.startedAt)}</small>
                <Time start={l.startedAt} end={l.endedAt} />
                <code className="right">{short(l.revision)}</code>
                <ChevronRight />
              </div>
            </button>
          ))}
        </div>
      ) : (
        <Empty icon={<Clock3 />} title="暂无运行记录">
          <p>每次启动都会独立保存结果和日志。</p>
        </Empty>
      )}
    </div>
  );
}

export function Settings({
  data,
  p,
  act,
  confirm,
  forget,
}: {
  data: Snapshot;
  p: Project;
  act: Act;
  confirm: (d: Dialog) => void;
  forget: () => void;
}) {
  const [jdks, set] = useState<Jdk[]>([]);
  const [home, setHome] = useState(p.javaHome ?? '');
  const [msg, setMsg] = useState('');
  const [copied, setCopied] = useState('');
  const quote = (path: string) => "'" + path.replaceAll("'", "''") + "'";
  const cli = data.service.cli ?? 'mcdev';
  const inspectCommand =
    (cli.endsWith('.exe') ? '& ' : '') + quote(cli) + ' -p ' + quote(p.root) + ' inspect --json';
  useEffect(() => {
    rpc<Jdk[]>('jdks')
      .then(set)
      .catch((e) => setMsg(String(e)));
  }, []);
  const update = (args: Record<string, unknown>) =>
    act(async () => {
      await rpc('config', { projectId: p.id, ...args });
      setMsg('设置已保存，下次运行时生效');
    });
  return (
    <div className="stack">
      <div className="row between">
        <h2>工程设置</h2>
        <button
          className="link"
          onClick={() =>
            act(async () => {
              await rpc('inspect', argsFor(p));
              setMsg('已重新识别构建脚本');
            })
          }
        >
          <RefreshCw />
          重新识别
        </button>
      </div>
      <div className="stack smallGap">
        <b>构建环境</b>
        <div className="row">
          <Folder />
          <span className="ellip grow" title={p.gradleRoot}>
            {p.gradleRoot}
          </span>
          <CopyBtn value={p.gradleRoot} label="复制根目录" />
        </div>
        <p className="muted">
          Gradle {p.gradle ?? '版本未知'} · {p.modulePath || '根工程'}
        </p>
        <label className="row check">
          <input
            type="checkbox"
            checked={p.offline}
            onChange={(e) => update({ offline: e.target.checked })}
          />
          Gradle 离线模式
        </label>
      </div>
      <div className="stack smallGap">
        <label htmlFor="jdk">运行 JDK{p.java ? ' · 工程声明 Java ' + p.java : ''}</label>
        <select
          id="jdk"
          value={jdks.some((j) => j.home === home) || !home ? home : 'other'}
          onChange={(e) => {
            if (e.target.value !== 'other') setHome(e.target.value);
          }}
        >
          <option value="">自动 · 缺少 JAVA_HOME 时匹配工程 JDK</option>
          {jdks.map((j) => (
            <option value={j.home} key={j.home}>
              Java {j.major} · {j.vendor} · {j.home}
            </option>
          ))}
          {home && !jdks.some((j) => j.home === home) && <option value="other">自定义 JDK</option>}
        </select>
        <div className="row">
          <input
            className="grow"
            placeholder="或输入 JDK 的绝对路径"
            value={home}
            onChange={(e) => setHome(e.target.value)}
          />
          <button className="outline" onClick={() => update({ javaHome: home })}>
            保存
          </button>
        </div>
        {msg && <p className="muted">{msg}</p>}
      </div>
      <details>
        <summary>识别依据与警告</summary>
        {p.evidence.map((s) => (
          <p className="muted" key={s}>
            {s}
          </p>
        ))}
        {p.warnings.map((s) => (
          <p className="notice" key={s}>
            {s}
          </p>
        ))}
        {p.targets.map((t) => (
          <p key={t.task}>
            <code>{t.task}</code> · {t.guessed ? '未验证' : t.source}
          </p>
        ))}
      </details>
      <div className="stack smallGap">
        <b>连接你的 Agent</b>
        <p className="muted">将这条命令交给 AI，直接定位当前工程和本机 CLI。</p>
        <div className="command">
          <code className="ellip" title={inspectCommand}>
            {inspectCommand}
          </code>
          <CopyBtn value={inspectCommand} label="复制 Agent 命令" />
        </div>
        <p className="muted">
          全局模式可切换已登记的工程，也能添加其他本机工程。只授权一个工程时选固定模式。
        </p>
        {[true, false].map((global) => (
          <button
            key={String(global)}
            className="outline"
            onClick={() =>
              act(async () => {
                await navigator.clipboard.writeText(mcpConfig(cli, global ? undefined : p.root));
                setCopied(global ? '已复制全局 MCP 配置' : '已复制固定工程 MCP 配置');
              })
            }
          >
            {global ? '复制全局 MCP 配置' : '复制当前工程的 MCP 配置'}
          </button>
        ))}
        {copied && (
          <p role="status" className="muted">
            {copied}
          </p>
        )}
      </div>
      <div>
        <b>运行服务 · v{data.service.version}</b>
        <div className="row">
          <span className="muted grow ellip" title={data.service.home}>
            {data.service.home}
          </span>
          <CopyBtn value={data.service.home} label="复制数据目录" />
        </div>
        <p className="muted">关闭窗口会最小化到托盘。退出桌面后，运行中的任务仍将继续。</p>
      </div>
      <button
        className="outline red"
        onClick={() =>
          confirm({
            title: '从列表移除工程？',
            description: '保留工程文件、运行记录与已提交的验收反馈。',
            label: '移除',
            danger: true,
            onConfirm: forget,
          })
        }
      >
        <Trash2 />
        从列表移除
      </button>
    </div>
  );
}
