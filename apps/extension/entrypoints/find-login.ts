import { browser } from 'wxt/browser';
import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script';

import { findFields } from '../fields';

export default defineUnlistedScript(async () => {
  const { username, password } = findFields();
  if (username || password) await browser.runtime.sendMessage({ type: 'login_frame' });
});
