import { browser } from 'wxt/browser';
import { defineBackground } from 'wxt/utils/define-background';

import { HOST_NAME } from '../identity';
import { listLogins } from '../logins';

export default defineBackground(() => {
  browser.runtime.onMessage.addListener((message, sender, respond) => {
    // Content scripts can send messages too, and a page must not learn which logins it has.
    if (sender.url !== browser.runtime.getURL('/popup.html') || message !== 'list_logins') return;
    currentTabLogins()
      .catch((e: unknown) => {
        console.error(e);
        return { site: '', error: 'internal' };
      })
      .then(respond);
    return true;
  });
});

async function currentTabLogins() {
  // Opening the popup grants `activeTab`, which is what makes `url` readable here.
  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  return listLogins(tab?.url, (request) =>
    browser.runtime.sendNativeMessage(HOST_NAME, request),
  );
}
