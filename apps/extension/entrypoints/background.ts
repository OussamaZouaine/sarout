import { browser } from 'wxt/browser';
import { defineBackground } from 'wxt/utils/define-background';

import { fillLogin, findLoginFrames, onLoginFrame } from '../frames';
import { HOST_NAME } from '../identity';
import { listLogins } from '../logins';

type Request =
  | { type: 'list_logins' }
  | { type: 'fill'; origin: string; item_id: string }
  | { type: 'login_frame' };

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
});

async function answer(request: Request, sender: Parameters<typeof onLoginFrame>[0]) {
  if (request.type === 'login_frame') return onLoginFrame(sender);
  // Content scripts can send messages too, and only the user's click in the popup may fill.
  if (sender.url !== browser.runtime.getURL('/popup.html')) return;

  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  if (request.type === 'fill') {
    if (tab?.id === undefined) return { error: 'no_fields' };
    return fillLogin(tab.id, request, inject('/fill-login.js'), ask);
  }
  const frames = tab?.id === undefined ? [] : await findLoginFrames(tab.id, inject('/find-login.js'));
  return listLogins(tab?.url, frames, ask);
}

const ask = (request: object) => browser.runtime.sendNativeMessage(HOST_NAME, request);

// `injectImmediately`: otherwise one frame that never finishes loading holds up all of them.
const inject = (file: '/fill-login.js' | '/find-login.js') => (tabId: number) =>
  browser.scripting.executeScript({
    target: { tabId, allFrames: true },
    files: [file],
    injectImmediately: true,
  });
