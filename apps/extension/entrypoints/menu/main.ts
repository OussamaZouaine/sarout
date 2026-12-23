import { browser } from 'wxt/browser';

import type { View } from '../../menu';
import { element, tile } from '../../ui';

// Says which menu this is. It means nothing outside the tab the background script gave it to.
const token = location.hash.slice(1);

const send = <T>(type: string, more: object = {}): Promise<T> =>
  browser.runtime.sendMessage({ type, token, ...more });

const buttons = () => [...document.querySelectorAll('button')];

function show(...nodes: Node[]) {
  document.querySelector('main')?.replaceChildren(...nodes);
  void send('menu_size', { height: document.body.offsetHeight });
  // The focus may be here already: the frame loads before the app answers, and ↻ is replaced.
  if (document.hasFocus()) focusFirst();
}

// Not scrolled into view: a mouse press also brings the focus, over a scrolled list.
const focusFirst = () => buttons()[0]?.focus({ preventScroll: true });

function render(view: View | null) {
  if (!view) return void send('menu_close');
  if (view.state === 'locked') {
    return show(
      element('h1', 'title', 'Unlock Sarout'),
      element('p', 'hint', 'Open the Sarout app, then click the field again.'),
    );
  }
  const site = element('p', 'site', `Sarout · ${view.site}`);
  if (view.state === 'logins') {
    const list = element('ul', 'logins');
    list.append(
      ...view.logins.map(({ item_id, title, username }) => {
        const text = element('span', 'text');
        text.append(
          element('span', 'name', title || 'Untitled'),
          element('span', 'username', username || 'No username'),
        );
        const button = element('button', 'login');
        button.append(tile(title), text);
        button.addEventListener('click', () => void send('menu_pick', { item_id }));
        const item = element('li', '');
        item.append(button);
        return item;
      }),
    );
    return show(site, list);
  }
  const again = element('button', 'button', '↻');
  again.ariaLabel = 'Generate another password';
  again.title = 'Generate another password';
  again.addEventListener('click', () => void send<View | null>('menu_again').then(render));
  const row = element('div', 'generated');
  row.append(element('span', 'password', view.password), again);
  const use = element('button', 'button primary', 'Use password');
  use.addEventListener('click', () => void send('menu_use'));
  show(site, element('h1', 'title', 'Strong password'), row, use);
}

// The page hands over the focus when the user reaches for the menu with the keyboard.
window.addEventListener('focus', focusFirst);

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') return void send('menu_close');
  if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
  event.preventDefault();
  const all = buttons();
  const at = all.indexOf(document.activeElement as HTMLButtonElement);
  all[(at + (event.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length]?.focus();
});

void send<View | null>('menu_get').then(render);
