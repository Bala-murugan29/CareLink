import { Component, type ErrorInfo, type ReactNode } from 'react';
import { AlertTriangle, RotateCcw } from 'lucide-react';

interface State {
  hasError: boolean;
}

export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { hasError: false };

  static getDerivedStateFromError(): State {
    return { hasError: true };
  }

  componentDidCatch(_error: Error, _info: ErrorInfo): void {
    // Error details intentionally withheld from UI per UI/UX §9 (no stack traces)
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex min-h-screen items-center justify-center bg-canvas p-6 text-ink">
          <div className="w-full max-w-md rounded-lg border border-line bg-surface p-6">
            <div className="flex items-center gap-2.5 text-danger">
              <AlertTriangle className="h-5 w-5" aria-hidden="true" />
              <h1 className="text-lg font-semibold">Something went wrong</h1>
            </div>
            <p className="mt-2 text-sm text-muted">
              This screen ran into an unexpected error. Any draft verification details remain saved locally.
            </p>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="mt-5 inline-flex min-h-[40px] items-center gap-2 rounded-md bg-primary px-4 py-2 text-sm font-medium text-on-primary transition-colors hover:bg-primary-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
            >
              <RotateCcw className="h-4 w-4" aria-hidden="true" />
              Reload application
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}
