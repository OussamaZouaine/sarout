import { browser } from 'wxt/browser';
import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script';

import { findFields } from '../fields';
import type { FrameMessage } from '../frames';

export default defineUnlistedScript(async () => {
  const { username, password } = findFields();
  if (username || password) {
    await browser.runtime.sendMessage({ type: 'login_frame' satisfies FrameMessage });
  }
});
