import { describe, it, expect } from 'vitest';
import {
  mcpConfig,
  elapsed,
  mergePage,
  severity,
  kindName,
  statusName,
  tone,
  isPending,
  type LogPage,
  type Verification,
} from './model';
describe('desktop presentation', () => {
  it('keeps time monotonic across day boundaries', () => {
    expect(elapsed(0, 25 * 3600000 + 93000)).toBe('25:01:33');
    expect(elapsed(100, 1)).toBe('00:00:00');
  });
  it('preserves incomplete results', () => {
    expect(tone('partial')).toBe('warn');
    expect(statusName('no_tests')).toBe('未运行测试');
    expect(tone('unknown')).not.toBe('good');
    expect(kindName('gametest')).toBe('GameTest');
  });
  it('filters log levels and keeps a bounded tail', () => {
    expect(severity('java.lang.AssertionError: test')).toBe('danger');
    expect(severity('1 optional tests failed')).toBe('danger');
    expect(severity('BUILD SUCCESSFUL')).toBe('success');
    expect(mergePage(['old', 'new'], { lines: ['tail'] } as LogPage, 2)).toEqual(['new', 'tail']);
  });
  it('groups bound and queued work without counting submitted feedback', () => {
    const pending = (state: string) => isPending({ state } as Verification);
    expect(['pending', 'bound', 'submitted', 'cancelled'].filter(pending)).toEqual([
      'pending',
      'bound',
    ]);
  });
});

it('global MCP omits paths and pinned mode preserves the directory', () => {
  const args = (root?: string) => JSON.parse(mcpConfig('mcdev', root)).mcpServers.mcdev.args;
  expect(args()).toEqual(['mcp']);
  expect(args('Mod 工程')).toEqual(['-p', 'Mod 工程', 'mcp']);
});
