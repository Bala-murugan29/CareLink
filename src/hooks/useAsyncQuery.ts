import { useCallback, useEffect, useRef, useState } from 'react';
import { ApiError } from '../api/client';
import type { CreateCaseRequest } from '../types/domain';

export interface AsyncQueryState<T> {
  status: 'loading' | 'success' | 'error';
  data: T | null;
  error: ApiError | null;
  isRefetching: boolean;
  refetch: () => void;
}

export function useAsyncQuery<T>(
  fetcher: (signal: AbortSignal) => Promise<T>,
  deps: unknown[],
  options: { enabled?: boolean; pollIntervalMs?: number } = {},
): AsyncQueryState<T> {
  const { enabled = true, pollIntervalMs } = options;
  const [status, setStatus] = useState<'loading' | 'success' | 'error'>(enabled ? 'loading' : 'success');
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [isRefetching, setIsRefetching] = useState(false);
  const [tick, setTick] = useState(0);
  const hasLoadedRef = useRef(false);
  const prevDepsRef = useRef<unknown[]>(deps);

  const refetch = useCallback(() => {
    setTick((n) => n + 1);
  }, []);

  useEffect(() => {
    const depsChanged =
      prevDepsRef.current.length !== deps.length ||
      deps.some((d, i) => !Object.is(d, prevDepsRef.current[i]));
    if (depsChanged) {
      prevDepsRef.current = deps;
      hasLoadedRef.current = false;
      setData(null);
      setError(null);
    }

    if (!enabled) {
      setStatus('success');
      return;
    }
    const controller = new AbortController();
    if (hasLoadedRef.current) {
      setIsRefetching(true);
    } else {
      setStatus('loading');
    }

    fetcher(controller.signal)
      .then((result) => {
        if (controller.signal.aborted) return;
        hasLoadedRef.current = true;
        setData(result);
        setError(null);
        setStatus('success');
        setIsRefetching(false);
      })
      .catch((err: unknown) => {
        if (controller.signal.aborted) return;
        if (err instanceof DOMException && err.name === 'AbortError') return;
        const normalized =
          err instanceof ApiError
            ? err
            : new ApiError({
                code: 'UNKNOWN',
                status: 0,
                message: err instanceof Error ? err.message : 'Request failed.',
                requestId: 'local',
                endpoint: 'unknown',
              });
        setError(normalized);
        setStatus('error');
        setIsRefetching(false);
      });

    return () => controller.abort();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, tick, ...deps]);

  useEffect(() => {
    if (!enabled || !pollIntervalMs || pollIntervalMs <= 0) return;
    const id = window.setInterval(() => setTick((n) => n + 1), pollIntervalMs);
    return () => window.clearInterval(id);
  }, [enabled, pollIntervalMs]);

  return { status, data, error, isRefetching, refetch };
}

export function useOnlineStatus(): boolean {
  const [online, setOnline] = useState(() => (typeof navigator !== 'undefined' ? navigator.onLine : true));
  useEffect(() => {
    const on = () => setOnline(true);
    const off = () => setOnline(false);
    window.addEventListener('online', on);
    window.addEventListener('offline', off);
    return () => {
      window.removeEventListener('online', on);
      window.removeEventListener('offline', off);
    };
  }, []);
  return online;
}

export function useNow(intervalMs = 1000, active = true): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), intervalMs);
    return () => window.clearInterval(id);
  }, [intervalMs, active]);
  return now;
}

export interface QueuedVerification {
  idempotency_key: string;
  queued_at: string;
  payload: CreateCaseRequest;
  last_error?: string;
}

const QUEUE_STORAGE_KEY = 'carelink_offline_case_queue_v1';

export function useOfflineCaseQueue() {
  const [queue, setQueue] = useState<QueuedVerification[]>(() => {
    try {
      const raw = localStorage.getItem(QUEUE_STORAGE_KEY);
      return raw ? (JSON.parse(raw) as QueuedVerification[]) : [];
    } catch {
      return [];
    }
  });

  const persist = useCallback((next: QueuedVerification[]) => {
    setQueue(next);
    try {
      localStorage.setItem(QUEUE_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage quota errors
    }
  }, []);

  const enqueue = useCallback(
    (item: QueuedVerification) => {
      const exists = queue.some((q) => q.idempotency_key === item.idempotency_key);
      persist(exists ? queue.map((q) => (q.idempotency_key === item.idempotency_key ? item : q)) : [item, ...queue]);
    },
    [queue, persist],
  );

  const remove = useCallback(
    (idempotencyKey: string) => {
      persist(queue.filter((q) => q.idempotency_key !== idempotencyKey));
    },
    [queue, persist],
  );

  const updateError = useCallback(
    (idempotencyKey: string, lastError: string) => {
      persist(queue.map((q) => (q.idempotency_key === idempotencyKey ? { ...q, last_error: lastError } : q)));
    },
    [queue, persist],
  );

  return { queue, enqueue, remove, updateError };
}
