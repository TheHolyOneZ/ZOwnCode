import { Component, type ReactNode } from "react";
import { Button } from "@/components/ui/button";

interface Props {
  children: ReactNode;
  scope: string;
}

export class CrashGuard extends Component<Props, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error(`ui crash in ${this.props.scope}`, error);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div role="alert" className="grid h-full min-h-[160px] w-full place-items-center p-6">
        <div className="lit-2 w-full max-w-[440px] rounded-card bg-glass px-5 py-4">
          <p className="text-ui font-medium text-fg">This part of ZOwnCode stopped working.</p>
          <p className="selectable mt-1 line-clamp-4 text-2xs leading-relaxed text-fg-3">
            {error.message || String(error)}
          </p>
          <div className="mt-3.5 flex gap-1.5">
            <Button variant="primary" size="sm" onClick={() => this.setState({ error: null })}>
              Try again
            </Button>
            <Button variant="secondary" size="sm" onClick={() => location.reload()}>
              Reload the app
            </Button>
          </div>
        </div>
      </div>
    );
  }
}
