import { resolveHospitalWsUrl } from '../config/env';
import type { BackendErrorCode, CaseWebSocketEvent } from '../types/domain';
import { ERROR_CODE_MESSAGES, generateUuid } from '../utils/format';

export class ApiError extends Error {
  readonly code: BackendErrorCode;
  readonly status: number;
  readonly requestId: string;
  readonly endpoint: string;
  readonly retryable: boolean;
  readonly retryAfterMs?: number;

  constructor(params: {
    code: BackendErrorCode;
    status: number;
    message?: string;
    requestId: string;
    endpoint: string;
    retryable?: boolean;
    retryAfterMs?: number;
  }) {
    super(params.message || ERROR_CODE_MESSAGES[params.code] || ERROR_CODE_MESSAGES.UNKNOWN);
    this.name = 'ApiError';
    this.code = params.code;
    this.status = params.status;
    this.requestId = params.requestId;
    this.endpoint = params.endpoint;
    this.retryable = params.retryable ?? (params.status >= 500 || params.status === 408 || params.status === 429 || params.status === 0);
    this.retryAfterMs = params.retryAfterMs;
  }
}

let bearerTokenProvider: () => string | null = () => null;
let extraHeadersProvider: () => Record<string, string> = () => ({});

export function setBearerTokenProvider(provider: () => string | null): void {
  bearerTokenProvider = provider;
}

export function setExtraHeadersProvider(provider: () => Record<string, string>): void {
  extraHeadersProvider = provider;
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE' | 'PATCH';
  body?: unknown;
  formData?: FormData;
  idempotencyKey?: string;
  signal?: AbortSignal;
  query?: Record<string, string | number | boolean | undefined | null>;
  headers?: Record<string, string>;
}

function mapStatusToCode(status: number): BackendErrorCode {
  if (status === 400) return 'SCHEMA_INVALID';
  if (status === 401) return 'UNAUTHORIZED';
  if (status === 403) return 'FORBIDDEN';
  if (status === 404) return 'ENDPOINT_NOT_CONFIGURED';
  if (status === 408) return 'MSG_EXPIRED';
  if (status === 409) return 'MSG_REPLAY';
  if (status === 412) return 'CONSENT_MISSING';
  if (status === 422) return 'IDENTITY_MISMATCH';
  if (status === 429) return 'RATE_LIMITED';
  if (status === 503 || status === 502 || status === 504) return 'UPSTREAM_UNAVAILABLE';
  if (status >= 500) return 'INTERNAL';
  return 'UNKNOWN';
}

export async function apiRequest<T>(
  baseUrl: string,
  path: string,
  options: RequestOptions = {},
): Promise<T> {
  const method = options.method || 'GET';
  const requestId = generateUuid();

  let url = `${baseUrl}${path.startsWith('/') ? path : `/${path}`}`;
  if (options.query) {
    const params = new URLSearchParams();
    for (const [k, v] of Object.entries(options.query)) {
      if (v !== undefined && v !== null && v !== '') {
        params.set(k, String(v));
      }
    }
    const qs = params.toString();
    if (qs) url += `?${qs}`;
  }

  const endpointLabel = `${method} ${url}`;
  const extraHeaders: Record<string, string> = {};
  for (const [k, v] of Object.entries(extraHeadersProvider())) {
    if (v) extraHeaders[k] = v;
  }

  const headers: Record<string, string> = {
    Accept: 'application/json',
    'X-Request-Id': requestId,
    ...extraHeaders,
    ...(options.headers || {}),
  };

  const token = bearerTokenProvider();
  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }

  if (method === 'POST' || method === 'PUT') {
    headers['Idempotency-Key'] = options.idempotencyKey || generateUuid();
  }

  let fetchBody: BodyInit | undefined;
  if (options.formData) {
    fetchBody = options.formData;
  } else if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    fetchBody = JSON.stringify(options.body);
  }

  let response: Response;
  try {
    response = await fetch(url, {
      method,
      headers,
      body: fetchBody,
      signal: options.signal,
    });
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw err;
    }
    throw new ApiError({
      code: 'NETWORK_ERROR',
      status: 0,
      requestId,
      endpoint: endpointLabel,
      retryable: true,
    });
  }

  const contentType = response.headers.get('content-type') || '';
  const serverReqId = response.headers.get('x-request-id') || requestId;

  if (response.status === 204) {
    return undefined as T;
  }

  const isJson = contentType.includes('application/json');

  if (!response.ok) {
    if (isJson) {
      try {
        const parsed = (await response.json()) as {
          code?: BackendErrorCode;
          message?: string;
          retryable?: boolean;
          retry_after_ms?: number;
        };
        const code = parsed.code && parsed.code in ERROR_CODE_MESSAGES ? parsed.code : mapStatusToCode(response.status);
        throw new ApiError({
          code,
          status: response.status,
          message: parsed.message || ERROR_CODE_MESSAGES[code],
          requestId: serverReqId,
          endpoint: endpointLabel,
          retryable: parsed.retryable,
          retryAfterMs: parsed.retry_after_ms,
        });
      } catch (e) {
        if (e instanceof ApiError) throw e;
      }
    }
    const code = mapStatusToCode(response.status);
    throw new ApiError({
      code,
      status: response.status,
      requestId: serverReqId,
      endpoint: endpointLabel,
    });
  }

  // Guard against SPA HTML fallback returning 200 OK when backend server is not yet attached
  if (!isJson) {
    throw new ApiError({
      code: 'ENDPOINT_NOT_CONFIGURED',
      status: 503,
      requestId: serverReqId,
      endpoint: endpointLabel,
      retryable: true,
    });
  }

  try {
    return (await response.json()) as T;
  } catch {
    throw new ApiError({
      code: 'INTERNAL',
      status: response.status,
      message: 'Received malformed JSON from the backend endpoint.',
      requestId: serverReqId,
      endpoint: endpointLabel,
      retryable: false,
    });
  }
}

export type WsConnectionState = 'connecting' | 'connected' | 'reconnecting' | 'disconnected';

export function subscribeCaseUpdates(params: {
  caseId?: string;
  onEvent: (event: CaseWebSocketEvent) => void;
  onStateChange: (state: WsConnectionState) => void;
}): () => void {
  const wsUrl = resolveHospitalWsUrl(params.caseId);
  if (!wsUrl || typeof WebSocket === 'undefined') {
    params.onStateChange('disconnected');
    return () => {};
  }

  let closed = false;
  let socket: WebSocket | null = null;
  let attempt = 0;
  let retryTimer: number | null = null;
  const maxAttempts = 5;

  const connect = () => {
    if (closed) return;
    params.onStateChange(attempt === 0 ? 'connecting' : 'reconnecting');
    try {
      socket = new WebSocket(wsUrl);
    } catch {
      params.onStateChange('disconnected');
      return;
    }

    socket.onopen = () => {
      attempt = 0;
      params.onStateChange('connected');
    };

    socket.onmessage = (msg) => {
      try {
        const parsed = JSON.parse(String(msg.data)) as CaseWebSocketEvent;
        if (parsed && parsed.event) {
          params.onEvent(parsed);
        }
      } catch {
        // Ignore non-JSON frames
      }
    };

    socket.onclose = () => {
      if (closed) return;
      if (attempt >= maxAttempts) {
        params.onStateChange('disconnected');
        return;
      }
      attempt += 1;
      params.onStateChange('reconnecting');
      const delay = Math.min(15000, 1000 * 2 ** (attempt - 1));
      retryTimer = window.setTimeout(connect, delay);
    };

    socket.onerror = () => {
      socket?.close();
    };
  };

  connect();

  return () => {
    closed = true;
    if (retryTimer !== null) window.clearTimeout(retryTimer);
    if (socket && (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)) {
      socket.close();
    }
    params.onStateChange('disconnected');
  };
}
