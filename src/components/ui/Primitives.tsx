import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  Clock,
  Info,
  Loader2,
  PlugZap,
  RefreshCw,
  WifiOff,
  X,
  XCircle,
} from 'lucide-react';
import {
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from 'react';
import type { ApiError } from '../../api/client';
import { usePreferences } from '../../context/PreferencesContext';

export type ButtonVariant = 'primary' | 'secondary' | 'danger' | 'success' | 'ghost';
export type ButtonSize = 'sm' | 'md' | 'lg';

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  loading?: boolean;
  icon?: ReactNode;
}

const VARIANT_CLASSES: Record<ButtonVariant, string> = {
  primary: 'bg-primary text-on-primary hover:bg-primary-hover border border-transparent',
  secondary: 'bg-surface text-ink hover:bg-subtle border border-line-strong',
  danger: 'bg-danger text-on-danger hover:opacity-90 border border-transparent',
  success: 'bg-success text-on-success hover:opacity-90 border border-transparent',
  ghost: 'bg-transparent text-muted hover:bg-subtle hover:text-ink border border-transparent',
};

const SIZE_CLASSES: Record<ButtonSize, string> = {
  sm: 'min-h-[36px] px-3 py-1.5 text-xs',
  md: 'min-h-[40px] px-4 py-2 text-sm',
  lg: 'min-h-[48px] px-5 py-2.5 text-sm sm:text-base',
};

export function Button({
  variant = 'secondary',
  size = 'md',
  loading = false,
  icon,
  children,
  className = '',
  disabled,
  type = 'button',
  ...rest
}: ButtonProps) {
  return (
    <button
      type={type}
      disabled={disabled || loading}
      className={`inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-md font-medium transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary disabled:cursor-not-allowed disabled:opacity-55 ${VARIANT_CLASSES[variant]} ${SIZE_CLASSES[size]} ${className}`}
      {...rest}
    >
      {loading ? <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" /> : icon}
      {children}
    </button>
  );
}

const baseInputClass =
  'w-full min-h-[40px] rounded-md border border-line-strong bg-surface px-3 py-2 text-sm text-ink placeholder:text-muted/70 transition-colors focus:border-primary focus:outline-2 focus:outline-offset-0 focus:outline-primary/25 disabled:cursor-not-allowed disabled:bg-subtle disabled:text-muted';

export function Input({
  className = '',
  invalid,
  highlightWarning,
  ...rest
}: InputHTMLAttributes<HTMLInputElement> & { invalid?: boolean; highlightWarning?: boolean }) {
  const ring = invalid
    ? 'border-danger focus:border-danger focus:outline-danger/25'
    : highlightWarning
      ? 'border-warning-icon bg-warning-soft/40 focus:border-warning-icon'
      : '';
  return <input className={`${baseInputClass} ${ring} ${className}`} aria-invalid={invalid || undefined} {...rest} />;
}

export function Select({
  className = '',
  invalid,
  children,
  ...rest
}: SelectHTMLAttributes<HTMLSelectElement> & { invalid?: boolean }) {
  const ring = invalid ? 'border-danger focus:border-danger focus:outline-danger/25' : '';
  return (
    <select className={`${baseInputClass} ${ring} ${className}`} aria-invalid={invalid || undefined} {...rest}>
      {children}
    </select>
  );
}

export function Textarea({
  className = '',
  invalid,
  ...rest
}: TextareaHTMLAttributes<HTMLTextAreaElement> & { invalid?: boolean }) {
  const ring = invalid ? 'border-danger focus:border-danger focus:outline-danger/25' : '';
  return <textarea className={`${baseInputClass} min-h-[88px] resize-y ${ring} ${className}`} aria-invalid={invalid || undefined} {...rest} />;
}

export function Field({
  label,
  htmlFor,
  required,
  hint,
  error,
  warning,
  children,
  className = '',
}: {
  label: string;
  htmlFor?: string;
  required?: boolean;
  hint?: string;
  error?: string;
  warning?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={`flex flex-col gap-1.5 ${className}`}>
      <label htmlFor={htmlFor} className="text-sm font-medium text-ink">
        {label}
        {required && <span className="ml-0.5 text-danger" aria-hidden="true">*</span>}
      </label>
      {children}
      {error && (
        <p role="alert" className="text-xs font-medium text-danger">
          {error}
        </p>
      )}
      {!error && warning && (
        <p className="flex items-center gap-1 text-xs font-medium text-warning">
          <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          {warning}
        </p>
      )}
      {!error && !warning && hint && <p className="text-xs text-muted">{hint}</p>}
    </div>
  );
}

export type SemanticTone = 'neutral' | 'info' | 'success' | 'warning' | 'danger';

/**
 * Unboxed semantic status label — always pairs icon + text (never hue-only, never pill capsules).
 */
export function StatusLabel({
  tone,
  label,
  icon,
  mono,
  className = '',
}: {
  tone: SemanticTone;
  label: string;
  icon?: ReactNode;
  mono?: boolean;
  className?: string;
}) {
  const toneClass: Record<SemanticTone, string> = {
    neutral: 'text-muted',
    info: 'text-info',
    success: 'text-success',
    warning: 'text-warning',
    danger: 'text-danger',
  };
  const DefaultIcon =
    tone === 'success'
      ? CheckCircle2
      : tone === 'warning'
        ? Clock
        : tone === 'danger'
          ? XCircle
          : tone === 'info'
            ? Info
            : AlertCircle;

  return (
    <span className={`inline-flex items-center gap-1.5 whitespace-nowrap text-xs font-medium ${toneClass[tone]} ${mono ? 'font-mono tabular-nums' : ''} ${className}`}>
      {icon ?? <DefaultIcon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />}
      <span>{label}</span>
    </span>
  );
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  className = '',
  fullWidth,
}: {
  options: Array<{ value: T; label: string; count?: number }>;
  value: T;
  onChange: (value: T) => void;
  ariaLabel: string;
  className?: string;
  fullWidth?: boolean;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`inline-flex items-center gap-1 rounded-md border border-line bg-subtle p-1 ${fullWidth ? 'w-full' : ''} ${className}`}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(opt.value)}
            className={`inline-flex min-h-[34px] shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded px-3 py-1.5 text-xs font-medium transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary ${fullWidth ? 'flex-1' : ''} ${
              active ? 'bg-surface text-ink shadow-xs' : 'text-muted hover:text-ink'
            }`}
          >
            <span>{opt.label}</span>
            {opt.count !== undefined && <span className="font-mono text-[11px] tabular-nums text-muted">{opt.count}</span>}
          </button>
        );
      })}
    </div>
  );
}

export function TabBar<T extends string>({
  tabs,
  value,
  onChange,
  ariaLabel,
}: {
  tabs: Array<{ value: T; label: string; count?: number; disabled?: boolean }>;
  value: T;
  onChange: (value: T) => void;
  ariaLabel: string;
}) {
  return (
    <div role="tablist" aria-label={ariaLabel} className="flex items-center gap-6 overflow-x-auto border-b border-line">
      {tabs.map((tab) => {
        const active = tab.value === value;
        return (
          <button
            key={tab.value}
            type="button"
            role="tab"
            aria-selected={active}
            disabled={tab.disabled}
            onClick={() => !tab.disabled && onChange(tab.value)}
            className={`relative inline-flex min-h-[42px] shrink-0 items-center gap-2 whitespace-nowrap border-b-2 pb-2.5 pt-2 text-sm font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary disabled:cursor-not-allowed disabled:opacity-45 ${
              active ? 'border-primary text-ink' : 'border-transparent text-muted hover:text-ink'
            }`}
          >
            <span>{tab.label}</span>
            {tab.count !== undefined && (
              <span className="font-mono text-xs tabular-nums text-muted">{tab.count}</span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function Modal({
  open,
  onClose,
  title,
  description,
  children,
  footer,
  maxWidth = 'max-w-lg',
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  maxWidth?: string;
}) {
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const prevFocused = document.activeElement as HTMLElement | null;
    dialogRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    document.addEventListener('keydown', onKey);
    document.body.style.overflow = 'hidden';
    return () => {
      document.removeEventListener('keydown', onKey);
      document.body.style.overflow = '';
      prevFocused?.focus();
    };
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[2px]" onMouseDown={onClose}>
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onMouseDown={(e) => e.stopPropagation()}
        className={`flex max-h-[90vh] w-full flex-col rounded-lg border border-line-strong bg-surface text-ink shadow-xl focus:outline-none ${maxWidth}`}
      >
        <div className="flex items-start justify-between gap-4 border-b border-line px-6 py-4">
          <div className="min-w-0">
            <h2 id={titleId} className="text-lg font-semibold leading-snug text-ink">
              {title}
            </h2>
            {description && <p className="mt-1 text-sm text-muted">{description}</p>}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close dialog"
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md text-muted transition-colors hover:bg-subtle hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>
        <div className="overflow-y-auto px-6 py-5">{children}</div>
        {footer && <div className="flex flex-wrap items-center justify-end gap-2.5 border-t border-line px-6 py-4">{footer}</div>}
      </div>
    </div>
  );
}

export function ConfirmReasonModal({
  open,
  onClose,
  onConfirm,
  title,
  description,
  confirmLabel,
  confirmVariant = 'danger',
  reasonLabel = 'Audit reason',
  reasonPlaceholder = 'Enter the reason for this action (will be logged with your name and timestamp)…',
  reasonPresets,
  minLength = 5,
  loading = false,
  error,
}: {
  open: boolean;
  onClose: () => void;
  onConfirm: (reason: string) => void | Promise<void>;
  title: string;
  description: string;
  confirmLabel: string;
  confirmVariant?: ButtonVariant;
  reasonLabel?: string;
  reasonPlaceholder?: string;
  reasonPresets?: string[];
  minLength?: number;
  loading?: boolean;
  error?: string | null;
}) {
  const [reason, setReason] = useState('');
  const [touched, setTouched] = useState(false);

  useEffect(() => {
    if (!open) {
      setReason('');
      setTouched(false);
    }
  }, [open]);

  const invalid = touched && reason.trim().length < minLength;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setTouched(true);
    if (reason.trim().length < minLength) return;
    void onConfirm(reason.trim());
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      description={description}
      footer={
        <>
          <Button variant="secondary" onClick={onClose} disabled={loading}>
            Cancel
          </Button>
          <Button variant={confirmVariant} type="submit" form="confirm-reason-form" loading={loading}>
            {confirmLabel}
          </Button>
        </>
      }
    >
      <form id="confirm-reason-form" onSubmit={handleSubmit} className="space-y-4">
        {reasonPresets && reasonPresets.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {reasonPresets.map((preset) => (
              <button
                key={preset}
                type="button"
                onClick={() => setReason(preset)}
                className="rounded-md border border-line bg-subtle px-2.5 py-1.5 text-xs font-medium text-ink transition-colors hover:border-line-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
              >
                {preset}
              </button>
            ))}
          </div>
        )}
        <Field
          label={reasonLabel}
          required
          error={invalid ? `Please provide at least ${minLength} characters.` : undefined}
        >
          <Textarea
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder={reasonPlaceholder}
            invalid={invalid}
            rows={3}
          />
        </Field>
        {error && (
          <p role="alert" className="text-xs font-medium text-danger">
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
}

export function Skeleton({ className = '' }: { className?: string }) {
  return <div aria-hidden="true" className={`rounded bg-subtle ${className}`} />;
}

export function TableSkeleton({ rows = 5, cols = 5 }: { rows?: number; cols?: number }) {
  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface" aria-busy="true" aria-label="Loading records">
      <div className="grid gap-4 border-b border-line bg-canvas/60 px-4 py-3" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
        {Array.from({ length: cols }).map((_, i) => (
          <Skeleton key={i} className="h-3.5 w-2/3" />
        ))}
      </div>
      <div className="divide-y divide-line">
        {Array.from({ length: rows }).map((_, r) => (
          <div key={r} className="grid items-center gap-4 px-4 py-3" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
            {Array.from({ length: cols }).map((_, c) => (
              <Skeleton key={c} className={`h-4 ${c === 0 ? 'w-4/5' : 'w-1/2'}`} />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

export function ApiErrorPanel({
  error,
  onRetry,
  title,
  compact = false,
  secondaryAction,
}: {
  error: ApiError;
  onRetry?: () => void;
  title?: string;
  compact?: boolean;
  secondaryAction?: ReactNode;
}) {
  const { t } = usePreferences();
  const isUnconnected = error.code === 'ENDPOINT_NOT_CONFIGURED' || error.code === 'NETWORK_ERROR';
  const Icon = isUnconnected ? PlugZap : AlertCircle;

  return (
    <div
      role="alert"
      className={`rounded-lg border border-line bg-surface ${compact ? 'p-4' : 'p-6'}`}
    >
      <div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex items-start gap-3">
          <Icon className={`mt-0.5 h-5 w-5 shrink-0 ${isUnconnected ? 'text-muted' : 'text-danger'}`} aria-hidden="true" />
          <div className="min-w-0 space-y-1">
            <h3 className="text-sm font-semibold text-ink">
              {title || (isUnconnected ? 'Waiting for backend endpoint' : 'Could not load data')}
            </h3>
            <p className="max-w-2xl text-sm text-muted">{error.message}</p>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-1 text-xs text-muted">
              <span className="font-mono tabular-nums">
                {t('common.endpoint')}: {error.endpoint}
              </span>
              <span aria-hidden="true">·</span>
              <span className="font-mono tabular-nums">
                {t('common.referenceId')}: {error.requestId.slice(0, 13)}
              </span>
            </div>
          </div>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {secondaryAction}
          {onRetry && (
            <Button variant="secondary" size="sm" onClick={onRetry} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.retry')}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}

export function EmptyStatePanel({
  title,
  description,
  action,
  icon,
  compact = false,
}: {
  title: string;
  description?: string;
  action?: ReactNode;
  icon?: ReactNode;
  compact?: boolean;
}) {
  return (
    <div className={`flex flex-col items-start justify-center rounded-lg border border-line bg-surface ${compact ? 'p-5' : 'p-8'}`}>
      {icon && <div className="mb-3 text-muted">{icon}</div>}
      <h3 className="text-sm font-semibold text-ink">{title}</h3>
      {description && <p className="mt-1 max-w-xl text-sm text-muted">{description}</p>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function OfflineBanner({ pendingCount = 0, onRetryQueue }: { pendingCount?: number; onRetryQueue?: () => void }) {
  const { t } = usePreferences();
  return (
    <div role="status" className="no-print border-b border-warning-line bg-warning-soft px-4 py-2.5 text-warning sm:px-6">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs font-medium sm:text-sm">
        <div className="flex items-center gap-2">
          <WifiOff className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{t('common.offlineBanner')}</span>
          {pendingCount > 0 && <span className="font-mono tabular-nums">({pendingCount} queued)</span>}
        </div>
        {pendingCount > 0 && onRetryQueue && (
          <button type="button" onClick={onRetryQueue} className="underline underline-offset-2 hover:opacity-80">
            Try sending now
          </button>
        )}
      </div>
    </div>
  );
}

export function MetricStrip({
  items,
}: {
  items: Array<{ label: string; value: string; hint?: string; tone?: SemanticTone }>;
}) {
  return (
    <div className="grid grid-cols-2 divide-y divide-line rounded-lg border border-line bg-surface md:grid-cols-4 md:divide-x md:divide-y-0">
      {items.map((item) => {
        const valColor =
          item.tone === 'success'
            ? 'text-success'
            : item.tone === 'warning'
              ? 'text-warning'
              : item.tone === 'danger'
                ? 'text-danger'
                : 'text-ink';
        return (
          <div key={item.label} className="flex flex-col gap-1 px-4 py-3.5 sm:px-5">
            <span className="text-xs font-medium text-muted">{item.label}</span>
            <span className={`font-mono text-xl font-semibold tabular-nums sm:text-2xl ${valColor}`}>{item.value}</span>
            {item.hint && <span className="text-xs text-muted">{item.hint}</span>}
          </div>
        );
      })}
    </div>
  );
}

export function PageIntro({
  title,
  description,
  actions,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
      <div className="min-w-0">
        <h1 className="text-balance text-xl font-semibold tracking-tight text-ink sm:text-2xl">{title}</h1>
        {description && <p className="mt-1 max-w-2xl text-sm text-muted">{description}</p>}
      </div>
      {actions && <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}
