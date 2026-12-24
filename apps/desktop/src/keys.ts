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
  // What the layout prints wins, so Ctrl+Z on Dvorak is not the key QWERTY has there.
  if (/^[a-z]$/i.test(key)) return key.toUpperCase();
  if (key === ',') return ',';
  if (key === '/' || key === '?') return '/';
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit) return digit[1];
  if (/^[!-~]$/.test(key)) return key;
  // A layout without Latin letters: the physical key, so Ctrl+L still locks in Arabic or Cyrillic.
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (code === 'Comma') return ',';
  if (code === 'Slash') return '/';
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
  'Ctrl+Shift+P',
  // Save page. The item form's own Ctrl+S still runs.
  'Ctrl+S',
]);

export function blockBrowserKeys(e: KeyboardEvent) {
  const pressed = chord(e);
  if (pressed && BROWSER.has(pressed)) e.preventDefault();
}

/** A modal dialog owns the keyboard, Escape included. */
export const dialogOpen = () => document.querySelector('dialog[open]') !== null;
