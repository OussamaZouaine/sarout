import { browser } from 'wxt/browser';

import type { Failure } from '../../logins';
import type { Offer } from '../../save';
import { element } from '../../ui';

const RETRY_MS = 2000;

const send = <T>(type: string, more: object = {}): Promise<T> =>
  browser.runtime.sendMessage({ type, ...more });

function button(label: string, className: string, click: (self: HTMLButtonElement) => void) {
  const node = element('button', `button ${className}`, label) as HTMLButtonElement;
  node.addEventListener('click', () => click(node));
  return node;
}

function show(...nodes: Node[]) {
  document.querySelector('main')?.replaceChildren(...nodes);
  void send('prompt_height', { height: document.body.offsetHeight });
}

function card(title: string, lines: Node[], ...buttons: Node[]) {
  const actions = element('div', 'actions');
  actions.append(button('Not now', '', () => void send('prompt_dismiss')), ...buttons);
  show(element('h1', 'title', title), ...lines, actions);
}

// What is on screen: redrawing the same card would take the focus away from it.
let drawn = '';

async function save() {
  const answer = await send<Failure | { ok: true }>('prompt_save');
  if (!('error' in answer)) return;
  drawn = '';
  if (answer.error === 'locked') return render();
  card('Sarout couldn’t save this', [element('p', 'hint', `Error: ${answer.error}`)]);
}

async function render() {
  const offer = await send<Offer | null>('prompt_get');
  if (!offer) return void send('prompt_close');
  if (offer.state === 'locked') setTimeout(render, RETRY_MS);
  if (drawn === JSON.stringify(offer)) return;
  drawn = JSON.stringify(offer);

  const site = element('p', 'site', offer.site);
  if (offer.state === 'locked') {
    return card('Unlock Sarout to save this', [
      site,
      element('p', 'hint', 'Open the Sarout app. This waits for two minutes.'),
    ]);
  }
  const account = element('p', 'hint', `${offer.username || 'No username'} · ••••••••`);
  const update = offer.state === 'changed';
  card(
    update ? `Update “${offer.title || 'Untitled'}”?` : 'Save to Sarout?',
    [site, account],
    button(update ? 'Update' : 'Save', 'primary', (self) => {
      self.disabled = true;
      void save();
    }),
  );
}

void render();
