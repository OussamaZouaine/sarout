import type { ReactNode, Ref } from 'react';
import { AppIcon, type KeyState } from './Logo';

export function Gate({ children }: { children: ReactNode }) {
  return (
    <main className="flex h-svh flex-col overflow-y-auto bg-background px-6 py-8 text-foreground">
      <h1 className="sr-only">Sarout</h1>
      <div className="m-auto flex w-full max-w-sm flex-col gap-6">{children}</div>
    </main>
  );
}

export function GateHeader({
  id,
  title,
  description,
  step,
  keyState = 'idle',
  titleRef,
}: {
  id: string;
  title: string;
  description: ReactNode;
  step?: string;
  keyState?: KeyState;
  titleRef?: Ref<HTMLHeadingElement>;
}) {
  return (
    <div className="flex flex-col items-center gap-2 text-center">
      <AppIcon state={keyState} className="mb-3 size-18" />
      {step && <p className="text-sm text-muted-foreground">{step}</p>}
      <h2
        id={id}
        ref={titleRef}
        tabIndex={titleRef ? -1 : undefined}
        className="font-heading text-2xl font-semibold tracking-tight text-balance outline-none"
      >
        {title}
      </h2>
      <p className="text-sm text-pretty text-muted-foreground">{description}</p>
    </div>
  );
}
