import type { ReactNode, Ref } from 'react';
import { Khatam, type KhatamState } from './Khatam';
import { Logo } from './Logo';

export function Gate({ children }: { children: ReactNode }) {
  return (
    <main className="flex h-svh flex-col bg-background text-foreground">
      <h1 className="flex items-center gap-2 px-6 pt-5 font-heading text-sm font-semibold text-muted-foreground">
        <Logo className="size-5 text-foreground" />
        Sarout
      </h1>
      <div className="flex flex-1 flex-col items-center justify-center overflow-y-auto px-6 pb-16">
        <div className="flex w-full max-w-sm flex-col gap-6">{children}</div>
      </div>
    </main>
  );
}

export function GateHeader({
  id,
  title,
  description,
  step,
  khatam = 'still',
  shake,
  titleRef,
}: {
  id: string;
  title: string;
  description: ReactNode;
  step?: string;
  khatam?: KhatamState;
  shake?: number;
  titleRef?: Ref<HTMLHeadingElement>;
}) {
  return (
    <div className="flex flex-col items-center gap-2 text-center">
      <Khatam state={khatam} shake={shake} className="mb-3 size-16" />
      {step && (
        <p className="text-xs font-medium tracking-wide text-muted-foreground uppercase">{step}</p>
      )}
      <h2
        id={id}
        ref={titleRef}
        tabIndex={titleRef ? -1 : undefined}
        className="font-heading text-2xl font-semibold text-balance outline-none"
      >
        {title}
      </h2>
      <p className="text-sm text-pretty text-muted-foreground">{description}</p>
    </div>
  );
}
