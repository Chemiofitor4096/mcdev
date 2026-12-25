import { useState, useEffect, useCallback, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Square, Copy } from 'lucide-react';
import { createRoot } from 'react-dom/client';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { isTauri } from '@tauri-apps/api/core';
import {
  FolderOpen,
  Plus,
  Pin,
  PinOff,
  Settings2,
  ChevronDown,
  PanelTop,
  Terminal,
  ClipboardCheck,
  History as Timeline,
  Check,
  AlertTriangle,
  X,
  LoaderCircle,
  ArrowRight,
} from 'lucide-react';
import { Run } from './Run';
import { Logs, History, Settings } from './Panels';
import { Landscape } from './Landscape';
import Verify from './Verify';
import { Confirm, CopyBtn, type Dialog } from './common';
import {
  isPending,
  rpc,
  pickFolder,
  pinWindow,
  loaderName,
  type Snapshot,
  type Project,
  type Tab,
  type Launch,
  type Verification,
} from './model';
import './style.css';

const tabs = [
  ['run', '运行', PanelTop],
  ['log', '日志', Terminal],
  ['verify', '验收', ClipboardCheck],
  ['history', '历史', Timeline],
] as const;

function WindowButtons() {
  const [max, setMax] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    const w = getCurrentWindow();
    const sync = () => void w.isMaximized().then(setMax);
    sync();
    const unsubscribe = w.onResized(sync);
    return () => {
      void unsubscribe.then((f) => f());
    };
  }, []);
  return (
    <div className="windowButtons">
      <button aria-label="最小化" title="最小化" onClick={() => getCurrentWindow().minimize()}>
        <Minus />
      </button>
      <button
        aria-label={max ? '还原' : '最大化'}
        title={max ? '还原' : '最大化'}
        onClick={() => getCurrentWindow().toggleMaximize()}
      >
        {max ? <Copy /> : <Square />}
      </button>
      <button aria-label="关闭到托盘" title="关闭到托盘" onClick={() => getCurrentWindow().close()}>
        <X />
      </button>
    </div>
  );
}
function App() {
  const [data, setData] = useState<Snapshot>();
  const [selected, setSelected] = useState(() => localStorage.getItem('project') ?? '');
  const [tab, setTab] = useState<Tab>('run');
  const [dialog, setDialog] = useState<Dialog>();
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState('');
  const [connection, setConnection] = useState('');
  const [opin, setPin] = useState(false);
  const [drag, setDrag] = useState(false);
  const [logId, setLogId] = useState<string>();
  const [back, setBack] = useState<Tab>();
  const [verification, setVerification] = useState<string>();
  const [menu, setMenu] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const seq = useRef(0);
  const current = data?.projects.find((p) => p.id === selected) ?? data?.projects[0];
  const count = data?.verifications.filter(isPending).length ?? 0;
  const refresh = useCallback(async () => {
    const n = ++seq.current;
    try {
      const next = await rpc<Snapshot>('snapshot');
      if (n === seq.current) {
        setData(next);
        setConnection('');
      }
    } catch (e) {
      if (n === seq.current) setConnection(String(e));
    }
  }, []);
  useEffect(() => {
    let timer = 0,
      disposed = false;
    const loop = async () => {
      if (disposed) return;
      await refresh();
      if (!disposed) timer = window.setTimeout(loop, document.hidden ? 4500 : 1400);
    };
    loop();
    window.addEventListener('focus', refresh);
    return () => {
      disposed = true;
      clearTimeout(timer);
      window.removeEventListener('focus', refresh);
    };
  }, [refresh]);
  const act = useCallback(
    async (action: () => Promise<void>) => {
      setBusy(true);
      setNotice('');
      try {
        await action();
      } catch (e) {
        setNotice(String(e));
      } finally {
        await refresh();
        setBusy(false);
      }
    },
    [refresh],
  );
  const navigate = useCallback((name: Tab) => {
    setTab(name);
    setLogId(undefined);
    setBack(undefined);
    setVerification(undefined);
    setMenu(false);
    setNotice('');
  }, []);
  const select = useCallback(
    (id: string) => {
      localStorage.setItem('project', id);
      setSelected(id);
      navigate('run');
    },
    [navigate],
  );
  const add = useCallback(
    (path?: string) =>
      act(async () => {
        setMenu(false);
        const root = path ?? (await pickFolder());
        if (!root) return;
        const items = await rpc<Project[]>('add', { root });
        const first =
          items.find((item) => item.targets.some((t) => t.kind === 'client')) ?? items[0];
        if (first) select(first.id);
      }),
    [act, select],
  );
  useEffect(() => {
    if (!isTauri()) return;
    const unsub = getCurrentWebview().onDragDropEvent((e) => {
      setDrag(e.payload.type === 'enter' || e.payload.type === 'over');
      if (e.payload.type === 'drop') add(e.payload.paths[0]);
    });
    return () => {
      unsub.then((f) => f()).catch(() => {});
    };
  }, [add]);
  useEffect(() => {
    if (panel.current) panel.current.scrollTop = 0;
  }, [tab, current?.id, verification]);
  useEffect(() => {
    const close = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !dialog) {
        if (menu) setMenu(false);
        else if (verification) setVerification(undefined);
        else if (tab === 'settings') navigate('run');
      }
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [dialog, menu, tab, verification, navigate]);
  const choose = (v?: Verification) => {
    if (v) select(v.projectId);
    setTab('verify');
    setVerification(v?.id);
  };
  const showLog = (l: Launch) => {
    setLogId(l.id);
    setBack(tab);
    setTab('log');
  };
  const togglePin = () =>
    act(async () => {
      await pinWindow(!opin);
      setPin(!opin);
    });
  const v = data?.verifications.find((v) => v.id === verification);
  const error = notice || connection || data?.service.lastError;
  return (
    <main className={tab === 'run' && current ? 'app home' : 'app'}>
      <header data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <img src="/mark.png" width={28} height={28} alt="" />
          MCDev
        </div>
        <div className="row right headerButtons">
          <button className="icon" title="添加工程" aria-label="添加工程" onClick={() => add()}>
            <Plus />
          </button>
          <button
            className={'icon ' + (opin ? 'on' : '')}
            aria-label={opin ? '取消置顶' : '窗口置顶'}
            title={opin ? '取消置顶' : '窗口置顶'}
            onClick={togglePin}
          >
            {opin ? <PinOff /> : <Pin />}
          </button>
          {current && (
            <button
              className={'icon ' + (tab === 'settings' ? 'on' : '')}
              title="工程设置"
              aria-label="工程设置"
              onClick={() => navigate(tab === 'settings' ? 'run' : 'settings')}
            >
              <Settings2 />
            </button>
          )}
        </div>
        <WindowButtons />
      </header>
      {current && data && (
        <>
          <div className="projectWrap">
            {tab === 'run' && (
              <Landscape live={data.active.some((l) => l.projectId === current.id)} />
            )}
            <button className="project" aria-expanded={menu} onClick={() => setMenu(!menu)}>
              <div className="grow">
                <div className="row">
                  <h2 className="ellip" title={current.root}>
                    {current.name}
                  </h2>
                  <ChevronDown />
                </div>
                <div className="meta ellip">
                  {loaderName(current.loader)}
                  {current.minecraft ? ' ' + current.minecraft : ''}
                  {current.java ? '  ·  Java ' + current.java : ''}
                  {current.modulePath ? '  ·  ' + current.modulePath : ''}
                </div>
              </div>
              {tab !== 'run' && data.active.some((l) => l.projectId === current.id) && (
                <span className="liveLight">运行中</span>
              )}
            </button>
            {menu && (
              <>
                <button
                  className="dismiss"
                  aria-label="关闭工程列表"
                  onClick={() => setMenu(false)}
                />
                <div className="projectMenu">
                  {data.projects.map((p) => (
                    <button key={p.id} onClick={() => select(p.id)}>
                      <div className="grow">
                        <b className="ellip">{p.name}</b>
                        <p className="ellip">{p.root}</p>
                      </div>
                      {p.id === current.id ? (
                        <Check />
                      ) : (
                        data.active.some((l) => l.projectId === p.id) && <i />
                      )}
                    </button>
                  ))}
                  <button className="link" onClick={() => add()}>
                    <FolderOpen />
                    打开其他工程
                  </button>
                </div>
              </>
            )}
          </div>
          <nav>
            {tabs.map(([name, title, Icon]) => (
              <button key={name} aria-pressed={tab === name} onClick={() => navigate(name)}>
                <Icon />
                {title}
                {name === 'verify' && count > 0 && <em>{count}</em>}
              </button>
            ))}
          </nav>
        </>
      )}
      {error && (
        <aside role="alert">
          <AlertTriangle />
          <span className="grow">{error}</span>
          <button
            className="icon"
            aria-label={connection ? '重试连接' : '关闭提示'}
            onClick={() => (connection ? refresh() : setNotice(''))}
          >
            {connection ? <Rotate /> : <X />}
          </button>
        </aside>
      )}
      <div className="body" ref={panel}>
        {current && data ? (
          <div className="page" key={current.id + '-' + tab}>
            {tab === 'run' && (
              <Run
                p={current}
                data={data}
                busy={busy}
                act={act}
                log={showLog}
                review={choose}
                settings={() => navigate('settings')}
                confirm={setDialog}
              />
            )}
            {tab === 'log' && (
              <Logs
                data={data}
                p={current}
                launchId={logId}
                back={
                  back
                    ? () => {
                        setTab(back);
                        setBack(undefined);
                        setLogId(undefined);
                      }
                    : undefined
                }
              />
            )}
            {tab === 'history' && (
              <History p={current} last={data.recent[current.id]} log={showLog} />
            )}
            {tab === 'settings' && (
              <Settings
                p={current}
                data={data}
                act={act}
                confirm={setDialog}
                forget={() =>
                  act(async () => {
                    await rpc('forget', { projectId: current.id });
                    select('');
                  })
                }
              />
            )}
            {tab === 'verify' && (
              <Verify
                project={current}
                data={data}
                act={act}
                busy={busy}
                log={showLog}
                choose={choose}
                confirm={setDialog}
                selected={v}
              />
            )}
          </div>
        ) : data ? (
          <section className="welcome">
            <div className="hero">
              <Landscape />
            </div>
            <h1>打开你的 Mod 工程</h1>
            <p>
              选择带有 Gradle 构建脚本的工程目录，
              <br />
              在这里启动游戏、查看日志和验收新功能。
            </p>
            <button className="primary" disabled={busy} onClick={() => add()}>
              <FolderOpen />
              选择工程目录
              <ArrowRight />
            </button>
            <small>也可以把文件夹拖到窗口里</small>
            <div className="cliHint">
              <div className="row">
                <Terminal />
                <b>与 AI 共用同一局游戏</b>
              </div>
              <p>在工程目录运行命令，任务会自动出现在这里。</p>
              <div className="command">
                <code>mcdev launch client --json</code>
                <CopyBtn value="mcdev launch client --json" />
              </div>
            </div>
          </section>
        ) : (
          <div className="empty">
            <LoaderCircle className="spin" />
            <p>正在连接本机运行服务…</p>
          </div>
        )}
      </div>
      <footer>
        <span className={'row ' + (connection ? 'bad' : 'good')}>
          {busy ? <LoaderCircle className="spin" /> : <i />}
          {connection ? '连接断开' : busy ? '正在处理' : data ? '服务已连接' : '正在连接'}
        </span>
        {data && (
          <span className="row">
            <span>{data.active.length} 个运行实例</span>
            <span className="sep" />v{data.service.version}
          </span>
        )}
      </footer>
      {dialog && <Confirm dialog={dialog} close={() => setDialog(undefined)} />}
      {drag && (
        <div className="drag">
          <FolderOpen />
          松开以添加工程
        </div>
      )}
    </main>
  );
}
function Rotate() {
  return <span>重试</span>;
}
createRoot(document.getElementById('root')!).render(<App />);
