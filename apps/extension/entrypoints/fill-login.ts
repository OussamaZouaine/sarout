import { browser } from 'wxt/browser';
import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script';

import { findReachableFields, isDisplayed } from '../fields';
import type { FrameMessage } from '../frames';
import type { Credentials } from '../logins';

/** Resolves to whether something was filled. */
export default defineUnlistedScript(async () => {
  const { username, password } = await findReachableFields();
  if (!username && !password) return false;

  const login: Credentials | undefined = await browser.runtime.sendMessage({
    type: 'want_login' satisfies FrameMessage,
  });
  if (!login) return false;
  // Checked again each time: the page ran while we waited, and runs on every event we send.
  const filledUsername = fill(username, login.username);
  if (!password) return filledUsername;
  return password.type === 'password' && fill(password, login.password);
});

function fill(field: HTMLInputElement | undefined, value: string) {
  if (!field || !value || !isDisplayed(field)) return false;
  field.focus();
  field.value = value;
  for (const type of ['input', 'change']) field.dispatchEvent(new Event(type, { bubbles: true }));
  return true;
}
