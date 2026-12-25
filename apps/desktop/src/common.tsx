import { useEffect, useState, type ReactNode } from 'react';
import { Check, Copy, X, AlertTriangle } from 'lucide-react';
import { statusName, tone, elapsed } from './model';
export function Badge({ state }: { state: string }) {
  return (
    <span className={'badge ' + tone(state)}>
      <i />
      {statusName(state)}
    </span>
  );
}
export function Time({ start, end }: { start: number; end: number | null }) {
  const [now, set] = useState(Date.now);
  useEffect(() => {
    if (!end) {
      const t = setInterval(() => set(Date.now()), 1000);
      return () => clearInterval(t);
    }
  }, [end]);
  return <time>{elapsed(start, end ?? now)}</time>;
}
export function CopyBtn({ value, label = '复制' }: { value: string; label?: string }) {
  const [copied, set] = useState(false);
  return (
    <button
      className="icon"
      title={copied ? '已复制' : label}
      aria-label={label}
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(value);
        } catch {
          const area = document.createElement('textarea');
          area.value = value;
          document.body.append(area);
          area.select();
          document.execCommand('copy');
          area.remove();
        }
        set(true);
        setTimeout(() => set(false), 1500);
      }}
    >
      {copied ? <Check /> : <Copy />}
    </button>
  );
}
export type Dialog = {
  title: string;
  description: string;
  label: string;
  onConfirm: () => void;
  danger?: boolean;
};
export function Confirm({ dialog, close }: { dialog: Dialog; close: () => void }) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [close]);
  return (
    <div className="shade" onClick={close}>
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-label={dialog.title}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="row">
          <AlertTriangle className={dialog.danger ? 'red' : 'pine'} />
          <h2>{dialog.title}</h2>
          <button className="icon right" aria-label="关闭" onClick={close}>
            <X />
          </button>
        </div>
        <p>{dialog.description}</p>
        <div className="row end">
          <button className="outline" autoFocus onClick={close}>
            取消
          </button>
          <button
            className={dialog.danger ? 'destructive' : 'primary'}
            onClick={() => {
              close();
              dialog.onConfirm();
            }}
          >
            {dialog.label}
          </button>
        </div>
      </div>
    </div>
  );
}
export function Empty({
  icon,
  title,
  children,
}: {
  icon: ReactNode;
  title: string;
  children: ReactNode;
}) {
  return (
    <section className="empty">
      {icon}
      <h2>{title}</h2>
      {children}
    </section>
  );
}
