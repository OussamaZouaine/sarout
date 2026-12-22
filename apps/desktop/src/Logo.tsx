import type { ComponentProps } from 'react';

function Key() {
  return (
    <g transform="rotate(45 32 32)">
      <path
        fill="currentColor"
        fillRule="evenodd"
        d="M32 7a13.5 13.5 0 0 1 0 27a13.5 13.5 0 0 1 0-27zM32 13.1L34.18 15.23L37.23 15.27L37.27 18.32L39.4 20.5L37.27 22.68L37.23 25.73L34.18 25.77L32 27.9L29.82 25.77L26.77 25.73L26.73 22.68L24.6 20.5L26.73 18.32L26.77 15.27L29.82 15.23z"
      />
      <path
        fill="none"
        stroke="currentColor"
        strokeWidth="6.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        d="M32 34v20.5m0-11h7.5M32 52h7.5"
      />
    </g>
  );
}

// The key from public/logo.svg without its tile, in currentColor so it follows the theme.
export function Logo(props: ComponentProps<'svg'>) {
  return (
    <svg viewBox="10 10 44 44" aria-hidden {...props}>
      <Key />
    </svg>
  );
}

export type KeyState = 'idle' | 'wrong' | 'open';

const CHECK_MS = 350;

// Resolves once the `open` check has been drawn; at once when Windows animations are off.
export const checkDrawn = () =>
  new Promise<void>((resolve) => {
    const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    setTimeout(resolve, still ? 0 : CHECK_MS);
  });

// public/logo.svg inline, so the key can move inside its tile. CSS in index.css.
export function AppIcon({ state, className }: { state: KeyState; className?: string }) {
  return (
    <svg viewBox="0 0 64 64" aria-hidden data-state={state} className={className}>
      <defs>
        <linearGradient id="app-icon-tile" x1="0" y1="0" x2="0.6" y2="1">
          <stop stopColor="#4b6bff" />
          <stop offset="1" stopColor="#2540d8" />
        </linearGradient>
      </defs>
      <rect width="64" height="64" rx="15" fill="url(#app-icon-tile)" />
      <g className="app-icon-key text-white">
        <Key />
      </g>
      <path
        className="app-icon-check"
        pathLength={1}
        fill="none"
        stroke="#fff"
        strokeWidth="6.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        d="M19 33.5l9 9 17.5-20"
      />
    </svg>
  );
}
