import { cn } from 'cn';

export type KhatamState = 'still' | 'turning' | 'open';

// The logo's bow as the lock: the squares counter-rotate while the KDF runs and fold into one as
// the key turns. `shake` restarts the wrong-password shake each time it changes (it keys the svg).
export function Khatam({
  state,
  shake = 0,
  className,
}: {
  state: KhatamState;
  shake?: number;
  className?: string;
}) {
  return (
    <svg
      key={shake}
      viewBox="13 4 38 38"
      aria-hidden
      data-state={state}
      data-shake={shake > 0 ? true : undefined}
      className={cn('khatam text-primary', className)}
    >
      <g className="khatam-turn">
        <g fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinejoin="round">
          <rect className="khatam-a" x="21" y="12" width="22" height="22" rx="1" />
          <rect className="khatam-b" x="21" y="12" width="22" height="22" rx="1" />
        </g>
        <circle cx="32" cy="23" r="3.5" fill="currentColor" />
      </g>
    </svg>
  );
}

export const KHATAM_OPEN_MS = 450;

export const prefersReducedMotion = () =>
  window.matchMedia('(prefers-reduced-motion: reduce)').matches;
