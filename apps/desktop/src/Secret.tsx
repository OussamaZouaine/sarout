import { cn } from 'cn';

// Digits and symbols in their own colours, so 0/O and l/1/| are told apart at a glance.
export function Secret({ value, className }: { value: string; className?: string }) {
  return (
    <span className={cn('font-mono break-all', className)}>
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
