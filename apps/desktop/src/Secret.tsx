import { cn } from 'cn';

// Digits and symbols in their own colours, so 0/O and l/1/| are told apart at a glance.
// select-none: a native copy would skip the 30 s clear, the clear on lock and the Win+V exclusion.
export function Secret({ value, className }: { value: string; className?: string }) {
  return (
    <span className={cn('font-mono break-all select-none', className)}>
      {[...value].map((c, i) => (
        <span
          key={i}
          className={/\p{Nd}/u.test(c) ? 'text-digit' : /[\p{L}\s]/u.test(c) ? undefined : 'text-symbol'}
        >
          {c}
        </span>
      ))}
    </span>
  );
}
