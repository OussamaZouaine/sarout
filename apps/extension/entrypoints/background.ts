import { browser } from 'wxt/browser';
import { defineBackground } from 'wxt/utils/define-background';

import type { Submitted } from '../capture';
import {
  fillLogin,
  findLoginFrames,
  type FrameMessage,
  onFrameMessage,
  type Pick,
} from '../frames';
import { HOST_NAME } from '../identity';
import { listLogins } from '../logins';
import { type MenuRequest, menuSessions } from '../menu-sessions';
import { accept, dismiss, LIVES_MS, offer, onSubmitted, type Store, waiting } from '../save';

type Request =
  | { type: 'list_logins' }
  | ({ type: 'fill' } & Pick)
  | { type: FrameMessage }
  | ({ type: 'submitted' } & Submitted)
  | { type: 'prompt_pending' | 'prompt_get' | 'prompt_save' | 'prompt_dismiss' | 'prompt_close' }
  | { type: 'prompt_height'; height: number }
  | MenuRequest;

type Sender = Parameters<typeof onFrameMessage>[1];

export default defineBackground(() => {
  browser.runtime.onMessage.addListener((request: Request, sender, respond) => {
    answer(request, sender)
      .catch((e: unknown) => {
        console.error(e);
        return { error: 'internal' };
      })
      .then(respond);
    return true;
  });
  browser.runtime.onConnect.addListener((port) => menus.connect(port));
  browser.tabs.onRemoved.addListener((tab) => {
    for (const key of ['save', 'user', 'made']) void store.remove(`${key}:${tab}`);
  });
  // An alarm, since the background script may be gone before a timer fires.
  browser.alarms.onAlarm.addListener(({ name }) => {
    const [kind, tab] = name.split(':');
    if (kind === 'made') return void store.remove(name);
    if (kind !== 'save') return;
    void dismiss(store, Number(tab)).then(() => tellTop(Number(tab), { type: 'prompt_close' }));
  });
});

const store: Store = {
  get: async (key) => (await browser.storage.session.get(key))[key],
  set: (key, value) => browser.storage.session.set({ [key]: value }),
  remove: (key) => browser.storage.session.remove(key),
};

async function answer(request: Request, sender: Sender) {
  if (request.type === 'login_frame' || request.type === 'want_login') {
    return onFrameMessage(request.type, sender);
  }
  if (sender.url === browser.runtime.getURL('/popup.html')) return fromPopup(request);
  const tab = sender.tab?.id;
  if (tab === undefined) return;
  if (sender.url?.startsWith(browser.runtime.getURL('/prompt.html'))) {
    return fromPrompt(request, tab);
  }
  if (sender.url?.startsWith(browser.runtime.getURL('/menu.html'))) {
    return menus.onMenu(request as MenuRequest, tab);
  }
  return fromPage(request, tab, sender);
}

// Content scripts speak for their page: nothing here gives them a saved login.
async function fromPage(request: Request, tab: number, sender: Sender) {
  if (request.type === 'prompt_pending') {
    return sender.frameId === 0 && waiting(store, tab);
  }
  if (request.type !== 'submitted' || !sender.origin?.startsWith('https://')) return;
  const { username, password } = request;
  if (typeof username !== 'string' || typeof password !== 'string') return;
  if (await onSubmitted(store, ask, tab, sender.origin, { username, password })) {
    await browser.alarms.create(`save:${tab}`, { delayInMinutes: LIVES_MS / 60_000 });
    await tellTop(tab, { type: 'prompt_show' });
  }
}

async function fromPrompt(request: Request, tab: number) {
  if (request.type === 'prompt_get') return offer(store, ask, tab);
  if (request.type === 'prompt_height' || request.type === 'prompt_close') {
    return tellTop(tab, request);
  }
  if (request.type === 'prompt_dismiss') {
    await dismiss(store, tab);
    return tellTop(tab, { type: 'prompt_close' });
  }
  if (request.type !== 'prompt_save') return;
  const saved = await accept(store, ask, tab);
  if ('ok' in saved) await tellTop(tab, { type: 'prompt_close' });
  return saved;
}

// The page may be between two documents; the new one asks for itself.
const tellTop = (tab: number, message: object) =>
  browser.tabs.sendMessage(tab, message, { frameId: 0 }).catch(() => {});

// Only the user's click in the popup may fill from there.
async function fromPopup(request: Request) {
  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  const tabId = tab?.id;
  if (request.type === 'fill') {
    if (tabId === undefined) return { error: 'no_fields' };
    const inject = (frame: number) => run('/fill-login.js', { tabId, frameIds: [frame] });
    return fillLogin(tabId, request, inject, ask);
  }
  if (request.type !== 'list_logins') return;
  const find = () => run('/find-login.js', { tabId: tabId ?? -1, allFrames: true });
  return listLogins(tab?.url, await findLoginFrames(tabId ?? -1, find), ask);
}

const ask = (request: object) => browser.runtime.sendNativeMessage(HOST_NAME, request);

const menus = menuSessions(store, ask, (key, when) => browser.alarms.create(key, { when }));

// `injectImmediately`: otherwise one frame that never finishes loading holds up all of them.
const run = (
  file: '/fill-login.js' | '/find-login.js',
  target: Parameters<typeof browser.scripting.executeScript>[0]['target'],
) => browser.scripting.executeScript({ target, files: [file], injectImmediately: true });
