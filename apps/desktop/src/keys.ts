export type Stroke = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'
>;

/** A key press as text, like `Ctrl+Shift+C` or `Escape`. Null with Alt, AltGr or the Windows key. */
export function chord(e: Stroke): string | null {
  if (e.altKey || e.metaKey) return null;
  return `${e.ctrlKey ? 'Ctrl+' : ''}${e.shiftKey ? 'Shift+' : ''}${keyName(e)}`;
}

function keyName({ key, code }: Stroke) {
  // The physical key, so Ctrl+L still locks on an Arabic or Cyrillic layout.
  if (/^Key[A-Z]$/.test(code)) {
    // Except for punctuation: AZERTY has its comma where QWERTY has M.
    return key === ',' || key === '/' || key === '?' ? (key === '?' ? '/' : key) : code.slice(3);
  }
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit) return digit[1];
  if (key === ',' || code === 'Comma') return ',';
  if (key === '/' || key === '?' || code === 'Slash') return '/';
  return key;
}

// What WebView2 would do by itself. Reloading locks the vault; printing would put it on paper.
const BROWSER = new Set([
  'F3',
  'F5',
  'F7',
  'Ctrl+F5',
  'Shift+F5',
  'Ctrl+F',
  'Ctrl+G',
  'Ctrl+J',
  'Ctrl+P',
  'Ctrl+R',
  'Ctrl+Shift+R',
]);

export function blockBrowserKeys(e: KeyboardEvent) {
  const pressed = chord(e);
  if (pressed && BROWSER.has(pressed)) e.preventDefault();
}

/** A modal dialog owns the keyboard, Escape included. */
export const dialogOpen = () => document.querySelector('dialog[open]') !== null;
