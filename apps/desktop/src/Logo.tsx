import type { ComponentProps } from 'react';

// The key from public/logo.svg without its tile, in currentColor so it follows the theme.
export function Logo(props: ComponentProps<'svg'>) {
  return (
    <svg viewBox="10 4 44 56" aria-hidden {...props}>
      <g fill="none" stroke="currentColor" strokeWidth="3" strokeLinejoin="round">
        <rect x="21" y="12" width="22" height="22" rx="1" />
        <rect x="21" y="12" width="22" height="22" rx="1" transform="rotate(45 32 23)" />
      </g>
      <g fill="currentColor">
        <circle cx="32" cy="23" r="3.5" />
        <rect x="29.5" y="38.5" width="5" height="19.5" rx="1.5" />
        <rect x="33" y="47.5" width="7.5" height="4" rx="1" />
        <rect x="33" y="53.5" width="5.5" height="4" rx="1" />
      </g>
    </svg>
  );
}
