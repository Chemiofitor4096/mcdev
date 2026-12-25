import { invoke } from '@tauri-apps/api/core';
export type Target = {
  task: string;
  kind: string;
  mode: string;
  guessed: boolean;
  source: string;
  gameDir?: string;
};
export type Project = {
  id: string;
  name: string;
  root: string;
  loader: string;
  minecraft: string | null;
  java: number | null;
  javaHome: string | null;
  gradleRoot: string;
  modulePath: string;
  offline: boolean;
  gradle: string | null;
  wrapper: boolean;
  targets: Target[];
  warnings: string[];
  evidence: string[];
};
export type Jdk = { home: string; major: number; vendor: string };
export type Conclusion = {
  verdict: string;
  summary: string;
  evidence: string[];
  failedRequired: number | null;
  failedOptional: number | null;
  total: number | null;
  failedNames: string[];
  hints: string[];
  gameExit: number | null;
};
export type Launch = {
  id: string;
  projectId: string;
  revision: string;
  target: Target;
  state: string;
  startedAt: number;
  endedAt: number | null;
  gradleExit: number | null;
  stopRequested: boolean;
  humanControl: boolean;
  conclusion: Conclusion | null;
  readyAt: number | null;
  readyEvidence: string | null;
  artifacts: string[];
};
export type Answer = { id: string; status: 'pass' | 'fail' | 'skip' | ''; note: string };
export type Item = { id: string; how: string; expect: string };
export type Attempt = {
  launchId: string;
  boundAt: number;
  submittedAt: number | null;
  answers: Answer[];
  revision: string;
  verdict: string | null;
  source: string | null;
  evidence: string[];
  attachments: string[];
};
export type Verification = {
  id: string;
  projectId: string;
  goal: string;
  items: Item[];
  state: string;
  createdAt: number;
  updatedAt: number;
  launchId: string | null;
  revision: string;
  version: number;
  attempts: Attempt[];
  verdict: string | null;
};
export type Snapshot = {
  projects: Project[];
  active: Launch[];
  recent: Record<string, Launch | undefined>;
  verifications: Verification[];
  service: {
    version: string;
    home: string;
    cli: string | null;
    pid: number;
    lastError: string | null;
  };
};
export type LogPage = {
  launchId: string;
  lines: string[];
  nextCursor: number;
  hasMore: boolean;
  state: string;
  conclusion: Conclusion | null;
};
export type Panel = 'log' | 'history' | 'settings';
export type Act = (handler: () => Promise<void>) => Promise<void>;
export const rpc = <T>(op: string, args: Record<string, unknown> = {}) =>
  invoke<T>('rpc', { op, args });
export const pickFolder = () => invoke<string | null>('pick_folder');
export const pickImage = () => invoke<string | null>('pick_image');
export const pinWindow = (value: boolean) => invoke<void>('pin', { value });
export const isPending = (v: Verification) => v.state === 'pending' || v.state === 'bound';
export const short = (value: string) => value.slice(0, 8);
export const fileName = (p: string) => p.split(/[/\\]/).pop() ?? p;
export const kindName = (s: string) =>
  (
    ({
      client: '客户端',
      server: '服务端',
      gametest: 'GameTest',
      build: '构建',
      data: '数据生成',
      custom: '自定义任务',
    }) as Record<string, string>
  )[s] ?? s;
export const loaderName = (s: string) =>
  (
    ({
      neoforge: 'NeoForge',
      fabric: 'Fabric',
      forge: 'Forge',
      quilt: 'Quilt',
      unknown: '加载器未知',
    }) as Record<string, string>
  )[s] ?? s;
export const statusName = (s: string) =>
  (
    ({
      ready: '已就绪',
      starting: '启动中',
      running: '执行中',
      exited: '已退出',
      stopping: '正在停止',
      unmanaged: '仅可观察',
      unknown: '状态未知',
      passed: '通过',
      warning: '有警告',
      failed: '失败',
      error: '启动失败',
      no_tests: '未运行测试',
      aborted: '已停止',
      idle: '待启动',
      partial: '部分跳过',
      submitted: '已提交',
      cancelled: '已取消',
      pending: '待验收',
      bound: '待反馈',
    }) as Record<string, string>
  )[s] ?? s;
export const tone = (s: string) =>
  ['ready', 'passed'].includes(s)
    ? 'good'
    : ['failed', 'error'].includes(s)
      ? 'bad'
      : ['partial', 'warning', 'no_tests', 'unknown', 'unmanaged'].includes(s)
        ? 'warn'
        : ['running', 'starting', 'bound', 'pending'].includes(s)
          ? 'active'
          : 'quiet';
export const stateOf = (l?: Launch) => l?.conclusion?.verdict || l?.state || 'idle';
export const elapsed = (start: number, end: number) => {
  const sec = Math.max(0, Math.floor((end - start) / 1000));
  return [Math.floor(sec / 3600), Math.floor(sec / 60) % 60, sec % 60]
    .map((n) => String(n).padStart(2, '0'))
    .join(':');
};
export const stamp = (ts: number) =>
  new Intl.DateTimeFormat('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).format(new Date(ts));
export const argsFor = (p: Project, l?: Launch) => ({ projectId: p.id, launchId: l?.id });
export const severity = (line: string) =>
  /ERROR|FATAL|Exception|Caused by:|\bfailed\b|no test functions/i.test(line)
    ? 'danger'
    : /WARN|^\s*\(optional\)/i.test(line)
      ? 'caution'
      : /BUILD SUCCESSFUL|tests passed/i.test(line)
        ? 'success'
        : '';
export const activeOf = (data: Snapshot, p?: Project) =>
  data.active.find((l) => l.projectId === p?.id);
export function mergePage(previous: string[], page: LogPage, cap = 450) {
  return previous.concat(page.lines).slice(-cap);
}

export function mcpConfig(command: string, root?: string) {
  const args = root ? ['-p', root, 'mcp'] : ['mcp'];
  return JSON.stringify({ mcpServers: { mcdev: { command, args } } }, null, 2);
}
