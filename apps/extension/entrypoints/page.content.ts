// Runs on every https page: notices submitted logins and shows the save prompt. It reads what
// the user submits and never fills anything by itself. Rules: docs/FILL.md.

import { browser } from 'wxt/browser';
import { defineContentScript } from 'wxt/utils/define-content-script';

import { submission } from '../capture';
import { allInputs, isDisplayed, shadowOf } from '../fields';
import { type Overlay, overlay } from '../overlay';

const SUBMITS = /\b(log ?in|sign ?in|sign ?up|register|create|continue|next|submit|save|change|update|reset|join)\b/i;

/** The element acted on: the event only names the host of a shadow root. */
function actedOn(event: Event) {
  let target = event.composedPath()[0];
  while (target instanceof Element) {
    const inner = shadowOf(target)?.activeElement;
    if (!inner) break;
    target = inner;
  }
  return target;
}

/** The form that `event` submits, `null` for fields outside any form, else `undefined`. */
function submittedForm(event: Event): HTMLFormElement | null | undefined {
  const target = actedOn(event);
  if (!(target instanceof Element)) return undefined;
  if (event.type === 'submit') return target as HTMLFormElement;
  if (event instanceof KeyboardEvent) {
    return event.key === 'Enter' && target instanceof HTMLInputElement ? target.form : undefined;
  }
  const button = target.closest<HTMLElement>(
    'button, input[type=submit], input[type=button], input[type=image], [role=button]',
  );
  if (!button) return undefined;
  const form = button.closest('form');
  const submitter =
    form &&
    (button instanceof HTMLButtonElement || button instanceof HTMLInputElement) &&
    (button.type === 'submit' || button.type === 'image');
  // Pages that send their own requests often use a plain button.
  const label = `${button.textContent} ${button.getAttribute('value')} ${button.ariaLabel}`;
  return submitter || SUBMITS.test(label) ? form : undefined;
}

function onSubmit(event: Event) {
  // A page's own script can't make the extension offer to save anything.
  if (!event.isTrusted) return;
  const form = submittedForm(event);
  if (form === undefined) return;
  const found = submission(allInputs().filter((i) => i.form === form && isDisplayed(i)));
  if (found) void browser.runtime.sendMessage({ type: 'submitted', ...found });
}

/** The save prompt, at the top right of the tab. */
function prompts() {
  let prompt: Overlay | undefined;
  const close = () => {
    prompt?.remove();
    prompt = undefined;
  };
  const show = () => {
    close();
    prompt = overlay(browser.runtime.getURL('/prompt.html'), 'Sarout');
    prompt.place({ top: 12, right: 12, width: 320, height: 150 });
  };
  browser.runtime.onMessage.addListener((message: { type: string; height?: number }) => {
    if (message.type === 'prompt_show') show();
    else if (message.type === 'prompt_close') close();
    else if (message.type === 'prompt_height' && message.height) {
      prompt?.place({ top: 12, right: 12, width: 320, height: message.height });
    }
  });
  // A submit that loaded a new page: the prompt follows it.
  void browser.runtime.sendMessage({ type: 'prompt_pending' }).then((pending) => {
    if (pending) show();
  });
}

export default defineContentScript({
  matches: ['https://*/*'],
  allFrames: true,
  main() {
    for (const type of ['submit', 'click', 'keydown']) {
      document.addEventListener(type, onSubmit, true);
    }
    if (window === window.top) prompts();
  },
});
