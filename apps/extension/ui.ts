// Shared by the extension's own pages.

export function element(tag: string, className: string, text = '') {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

// Same hue as the desktop's Monogram.tsx, so an item has one colour in both places.
function hue(title: string) {
  let h = 0;
  for (const c of title) h = (h * 31 + (c.codePointAt(0) ?? 0)) % 360;
  return h;
}

export function tile(title: string) {
  const node = element('span', 'tile', [...title.trim()][0]?.toUpperCase() ?? '?');
  node.style.setProperty('--hue', String(hue(title)));
  node.ariaHidden = 'true';
  return node;
}
