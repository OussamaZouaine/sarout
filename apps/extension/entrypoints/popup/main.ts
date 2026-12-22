import { browser } from 'wxt/browser';

import type { Answer, Login } from '../../logins';

// A quick answer replaces nothing, so the popup doesn't flash.
const LOADING_MS = 300;
const SLOW_MS = 5000;

const PROBLEMS: Record<string, [title: string, hint: string]> = {
  locked: [
    'Unlock Sarout',
    'Open the Sarout app and enter your master password, then come back here.',
  ],
  app_unavailable: ['Sarout isn’t running', 'Start the Sarout app, then come back here.'],
  no_host: [
    'Sarout isn’t connected',
    'Install the Sarout app on this PC, or reinstall it if it’s already there.',
  ],
  refused_page: ['Sarout can’t fill this page', 'It only works on https websites with a full domain name.'],
  slow: ['Sarout isn’t answering', 'If this stays here, quit the Sarout app and start it again.'],
};

function element(tag: string, className: string, text = '') {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

function show(...nodes: Node[]) {
  document.querySelector('main')?.replaceChildren(...nodes);
}

function notice(title: string, hint: string) {
  show(element('h1', 'title', title), element('p', 'hint', hint));
}

function problem(code: string) {
  const [title, hint] = PROBLEMS[code] ?? [
    'Something went wrong',
    `Quit the Sarout app and start it again. (Error: ${code})`,
  ];
  notice(title, hint);
}

// Same hue as the desktop's Monogram.tsx, so an item has one colour in both places.
function hue(title: string) {
  let h = 0;
  for (const c of title) h = (h * 31 + (c.codePointAt(0) ?? 0)) % 360;
  return h;
}

function row({ title, username }: Login) {
  const tile = element('span', 'tile', [...title.trim()][0]?.toUpperCase() ?? '?');
  tile.style.setProperty('--hue', String(hue(title)));
  tile.ariaHidden = 'true';
  const text = element('span', 'text');
  text.append(
    element('span', 'name', title || 'Untitled'),
    element('span', 'username', username || 'No username'),
  );
  const item = element('li', 'login');
  item.append(tile, text);
  return item;
}

function render(answer: Answer) {
  if ('error' in answer) return problem(answer.error);
  if (!answer.logins.length) {
    return notice(`No logins for ${answer.site}`, 'You can add one in the Sarout app.');
  }
  const list = element('ul', 'logins');
  list.append(...answer.logins.map(row));
  show(element('h1', 'site', answer.site), list);
}

const timers = [
  setTimeout(() => show(element('p', 'hint', 'Looking for logins…')), LOADING_MS),
  setTimeout(problem, SLOW_MS, 'slow'),
];
browser.runtime
  .sendMessage('list_logins')
  .then(render)
  .catch((e: unknown) => {
    console.error(e);
    problem('internal');
  })
  .finally(() => timers.forEach(clearTimeout));
