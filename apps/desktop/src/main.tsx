import { useState, useEffect, useCallback, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Settings as Gear, Box, Activity } from 'lucide-react';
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
  Terminal,
  History as Timeline,
  Check,
  AlertTriangle,
  X,
  LoaderCircle,
  ArrowRight,
} from 'lucide-react';
import { Run } from './Run';
import { Logs, History, Settings } from './Panels';
import Verify from './Verify';
import { Confirm, CopyBtn, type Dialog } from './common';
import {
  activeOf,
  mcpConfig,
  rpc,
  pickFolder,
  pinWindow,
  loaderName,
  type Snapshot,
  type Project,
  type Panel,
  type Launch,
  type Verification,
} from './model';
import './style.css';

function usePreference(key: string) {
  const [value, set] = useState(() => localStorage.getItem(key) === 'true');
  return [
    value,
    () => {
      localStorage.setItem(key, String(!value));
      set(!value);
    },
  ] as const;
}
function WindowButtons() {
  return (
    <div className="windowButtons">
      <button aria-label="最小化" title="最小化" onClick={() => getCurrentWindow().minimize()}>
        <Minus />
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
  const [panelName, setPanel] = useState<Panel>();
  const [prefs, setPrefs] = useState(false);
  const [localOnly, toggleLocal] = usePreference('local-inbox');
  const [noSummary, toggleSummary] = usePreference('hide-summary');
  const [pinDefault, toggleDefault] = usePreference('startup-pin');
  useEffect(() => {
    if (pinDefault)
      pinWindow(true)
        .then(() => setPin(true))
        .catch((e) => setNotice(String(e)));
  }, []);

  const [dialog, setDialog] = useState<Dialog>();
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState('');
  const [connection, setConnection] = useState('');
  const [opin, setPin] = useState(false);
  const [drag, setDrag] = useState(false);
  const [logId, setLogId] = useState<string>();
  const [back, setBack] = useState<Panel>();
  const [verification, setVerification] = useState<string>();
  const [menu, setMenu] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const seq = useRef(0);
  const current = data?.projects.find((p) => p.id === selected) ?? data?.projects[0];
  useEffect(() => {
    if (selected) localStorage.setItem('project', selected);
  }, [selected]);
  const active = current && data ? activeOf(data, current) : undefined;
  const refresh = useCallback(async () => {
    const n = ++seq.current;
    try {
      const next = await rpc<Snapshot>('snapshot');
      if (n === seq.current) {
        // Persist the initial fallback too. Newly registered projects sort first.
        setSelected((previous) =>
          next.projects.some((p) => p.id === previous) ? previous : (next.projects[0]?.id ?? ''),
        );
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
  const openPanel = useCallback((name?: Panel) => {
    setPanel(name);
    setLogId(undefined);
    setBack(undefined);
    setMenu(false);
    setNotice('');
  }, []);
  const select = useCallback(
    (id: string) => {
      localStorage.setItem('project', id);
      setSelected(id);
      openPanel();
      setVerification(undefined);
    },
    [openPanel],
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
    if (panel.current) {
      panel.current.scrollTop = 0;
      if (verification || panelName) panel.current.scrollIntoView({ block: 'nearest' });
      else panel.current.parentElement?.scrollTo(0, 0);
    }
  }, [panelName, current?.id, verification]);
  useEffect(() => {
    const close = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !dialog) {
        if (prefs) setPrefs(false);
        else if (menu) setMenu(false);
        else if (panelName) openPanel();
        else if (verification) setVerification(undefined);
      }
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [dialog, menu, panelName, verification, openPanel, prefs]);
  const choose = (v?: Verification) => {
    if (v) select(v.projectId);
    openPanel();
    setVerification(v?.id);
  };
  const showLog = (l: Launch) => {
    setLogId(l.id);
    setBack(panelName);
    setPanel('log');
  };
  const togglePin = () =>
    act(async () => {
      await pinWindow(!opin);
      setPin(!opin);
    });
  const v = data?.verifications.find((v) => v.id === verification);
  const error = notice || connection || data?.service.lastError;
  return (
    <main className={panelName || v ? 'app inspecting' : 'app'}>
      <header data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <img src="/mark.png" width={28} height={28} alt="" />
          MCDev
        </div>
        <div className="row right headerButtons">
          <button
            className={'icon ' + (opin ? 'on' : '')}
            aria-label={opin ? '取消置顶' : '窗口置顶'}
            title={opin ? '取消置顶' : '窗口置顶'}
            onClick={togglePin}
          >
            {opin ? <PinOff /> : <Pin />}
          </button>
          <button
            className="icon"
            aria-expanded={prefs}
            title="应用设置"
            aria-label="应用设置"
            onClick={() => setPrefs(!prefs)}
          >
            <Gear />
          </button>
        </div>
        <WindowButtons />
      </header>
      {prefs && (
        <>
          <button className="dismiss" aria-label="关闭应用设置" onClick={() => setPrefs(false)} />
          <div className="prefs stack">
            <div className="row between">
              <h2>应用设置</h2>
              <button className="icon" aria-label="关闭偏好" onClick={() => setPrefs(false)}>
                <X />
              </button>
            </div>
            <label>
              启动时窗口置顶
              <input type="checkbox" checked={pinDefault} onChange={toggleDefault} />
            </label>
            <label>
              显示上次运行摘要
              <input type="checkbox" checked={!noSummary} onChange={toggleSummary} />
            </label>
            <label>
              仅显示当前工程的验收清单
              <input type="checkbox" checked={localOnly} onChange={toggleLocal} />
            </label>
            {data?.service.cli && (
              <div>
                <div className="row between">
                  <b>全局 MCP 配置</b>
                  <CopyBtn label="复制全局 MCP 配置" value={mcpConfig(data.service.cli)} />
                </div>
                <small>允许 Agent 切换和添加本机工程</small>
              </div>
            )}
          </div>
        </>
      )}

      {current && data && (
        <>
          <div className="projectWrap">
            <div className="row projectHeading">
              <Box />
              当前工程
              <button
                className="icon right"
                title="添加工程"
                aria-label="添加工程"
                onClick={() => add()}
              >
                <Plus />
              </button>
              <button
                className="icon"
                title="工程设置"
                aria-label="工程设置"
                onClick={() => openPanel(panelName === 'settings' ? undefined : 'settings')}
              >
                <Settings2 />
              </button>
            </div>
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
          <div className="launchZone" hidden={!!(panelName || v) && !active} key={current.id}>
            <Run
              p={current}
              data={data}
              busy={busy}
              act={act}
              log={showLog}
              summary={!noSummary}
              settings={() => openPanel('settings')}
              confirm={setDialog}
            />
          </div>
          <div className="activityBar">
            <span className={'row ' + (active ? 'good' : 'muted')}>
              <Activity />
              {active ? '托管中' : '空闲'}
            </span>
            <button
              className="link sub"
              aria-expanded={panelName === 'log'}
              onClick={() => openPanel(panelName === 'log' ? undefined : 'log')}
            >
              <Terminal />
              日志
            </button>
            <button
              className="link sub"
              aria-expanded={panelName === 'history'}
              onClick={() => openPanel(panelName === 'history' ? undefined : 'history')}
            >
              <Timeline />
              历史
            </button>
          </div>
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
          <div className="page" key={current.id}>
            {panelName && (
              <div className="panelHead">
                <span>
                  {{ settings: '构建环境', history: '运行记录', log: '运行日志' }[panelName]}
                </span>
                <button className="icon" aria-label="收起" onClick={() => openPanel()}>
                  <X />
                </button>
              </div>
            )}
            {panelName === 'log' && (
              <Logs
                data={data}
                p={current}
                launchId={logId}
                back={
                  back
                    ? () => {
                        setPanel(back);
                        setBack(undefined);
                        setLogId(undefined);
                      }
                    : undefined
                }
              />
            )}
            {panelName === 'history' && (
              <History p={current} last={data.recent[current.id]} log={showLog} />
            )}
            {panelName === 'settings' && (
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
            <div hidden={!!panelName}>
              <Verify
                localOnly={localOnly}
                project={current}
                data={data}
                act={act}
                busy={busy}
                log={showLog}
                choose={choose}
                confirm={setDialog}
                selected={v}
              />
            </div>
          </div>
        ) : data ? (
          <section className="welcome">
            <div className="openFolder">
              <FolderOpen />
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
              <p>在工程目录运行命令，小窗会同步游戏状态。</p>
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
