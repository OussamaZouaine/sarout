import { browser } from 'wxt/browser';
import { defineBackground } from 'wxt/utils/define-background';

import {
  fillLogin,
  findLoginFrames,
  type FrameMessage,
  onFrameMessage,
  type Pick,
} from '../frames';
import { HOST_NAME } from '../identity';
import { listLogins } from '../logins';

type Request = { type: 'list_logins' } | ({ type: 'fill' } & Pick) | { type: FrameMessage };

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

async function answer(request: Request, sender: Parameters<typeof onFrameMessage>[1]) {
  if (request.type === 'login_frame' || request.type === 'want_login') {
    return onFrameMessage(request.type, sender);
  }
  // Content scripts can send messages too, and only the user's click in the popup may fill.
  if (sender.url !== browser.runtime.getURL('/popup.html')) return;

  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  const tabId = tab?.id;
  if (request.type === 'fill') {
    if (tabId === undefined) return { error: 'no_fields' };
    const inject = (frame: number) => run('/fill-login.js', { tabId, frameIds: [frame] });
    return fillLogin(tabId, request, inject, ask);
  }
  const find = () => run('/find-login.js', { tabId: tabId ?? -1, allFrames: true });
  return listLogins(tab?.url, await findLoginFrames(tabId ?? -1, find), ask);
}

const ask = (request: object) => browser.runtime.sendNativeMessage(HOST_NAME, request);

// `injectImmediately`: otherwise one frame that never finishes loading holds up all of them.
const run = (
  file: '/fill-login.js' | '/find-login.js',
  target: Parameters<typeof browser.scripting.executeScript>[0]['target'],
) => browser.scripting.executeScript({ target, files: [file], injectImmediately: true });
