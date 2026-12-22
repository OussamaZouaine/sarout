import { browser } from 'wxt/browser';

import type { Failure, Group, Listing, Login } from '../../logins';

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
  blocked_page: ['Sarout can’t fill this page', 'The browser doesn’t let extensions work here.'],
  no_fields: [
    'No login form found',
    'Open the page’s login form so its fields are visible, then try again.',
  ],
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

function row({ title, username, item_id }: Login, { origin, frames }: Group) {
  const tile = element('span', 'tile', [...title.trim()][0]?.toUpperCase() ?? '?');
  tile.style.setProperty('--hue', String(hue(title)));
  tile.ariaHidden = 'true';
  const text = element('span', 'text');
  text.append(
    element('span', 'name', title || 'Untitled'),
    element('span', 'username', username || 'No username'),
  );
  const button = element('button', 'login');
  button.append(tile, text, element('span', 'action', 'Fill'));
  button.addEventListener('click', () => {
    void request<Failure | { filled: true }>({ type: 'fill', origin, item_id, frames }, 'Filling…', () =>
      window.close(),
    );
  });
  const item = element('li', '');
  item.append(button);
  return item;
}

function render({ groups }: { groups: Group[] }) {
  const filled = groups.filter((g) => g.logins.length);
  if (!filled.length) {
    const sites = [...new Set(groups.map((g) => g.site))].join(' or ');
    return notice(`No logins for ${sites}`, 'You can add one in the Sarout app.');
  }
  show(
    ...filled.flatMap((g) => {
      const list = element('ul', 'logins');
      list.append(...g.logins.map((l) => row(l, g)));
      const site = g.frames.includes(0) ? g.site : `${g.site}, in a frame on this page`;
      return [element('h1', 'site', site), list];
    }),
  );
}

async function request<T extends object>(
  message: object,
  progress: string,
  done: (answer: Exclude<T, Failure>) => void,
) {
  const timers = [
    setTimeout(() => show(element('p', 'hint', progress)), LOADING_MS),
    setTimeout(problem, SLOW_MS, 'slow'),
  ];
  try {
    const answer: T = await browser.runtime.sendMessage(message);
    if ('error' in answer) problem(String(answer.error));
    else done(answer as Exclude<T, Failure>);
  } catch (e) {
    console.error(e);
    problem('internal');
  } finally {
    timers.forEach(clearTimeout);
  }
}

void request<Listing>({ type: 'list_logins' }, 'Looking for logins…', render);
