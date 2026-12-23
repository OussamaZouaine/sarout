import { IconAlertTriangle, IconNote } from '@tabler/icons-react';
import { cn } from 'cn';
import type { CSSProperties } from 'react';
import type { ItemSummary } from './items';

// A stable hue per title, so an item keeps its colour across sessions without storing one.
function hue(title: string) {
  let h = 0;
  for (const c of title) h = (h * 31 + (c.codePointAt(0) ?? 0)) % 360;
  return h;
}

export function Monogram({
  kind,
  title,
  className,
}: {
  kind: ItemSummary['kind'];
  title: string;
  className?: string;
}) {
  const base = 'flex shrink-0 items-center justify-center rounded-lg font-heading font-semibold';
  if (kind === 'note' || kind === 'unreadable') {
    const Icon = kind === 'note' ? IconNote : IconAlertTriangle;
    return (
      <span aria-hidden className={cn(base, 'bg-muted text-muted-foreground', className)}>
        <Icon className="size-[55%]" />
      </span>
    );
  }
  const letter = [...title.trim()][0]?.toUpperCase() ?? '?';
  return (
    <span
      aria-hidden
      style={{ '--hue': hue(title) } as CSSProperties}
      className={cn(
        base,
        'bg-[oklch(0.92_0.05_var(--hue))] text-[oklch(0.42_0.13_var(--hue))] dark:bg-[oklch(0.32_0.07_var(--hue))] dark:text-[oklch(0.88_0.08_var(--hue))]',
        className,
      )}
    >
      {letter}
    </span>
  );
}
