// Runs on every https page: the menu under a login field, submitted logins and the save prompt.
// It never fills anything without the user's click. Rules: docs/FILL.md.

import { browser } from 'wxt/browser';
import { defineContentScript } from 'wxt/utils/define-content-script';

import { submission } from '../capture';
import { allInputs, isDisplayed, shadowOf } from '../fields';
import { inlineMenu } from '../inline';
import { type Overlay, overlay } from '../overlay';

const SUBMITS = /\b(log ?in|sign ?in|sign ?up|register|create|continue|next|submit|save|change|update|reset|join)\b/i;

// A click, the Enter that caused it and the key itself report one submit.
const REPEAT_MS = 500;

/** Fields seen as passwords, since a "show password" button turns them into text fields. */
const passwords = new WeakSet<HTMLInputElement>();

const asTyped = (input: HTMLInputElement) =>
  passwords.has(input) || /-password\b/.test(input.autocomplete)
    ? {
        type: 'password',
        autocomplete: input.autocomplete,
        form: input.form,
        name: input.name,
        id: input.id,
        placeholder: input.placeholder,
        labels: input.labels,
        getAttribute: (name: string) => input.getAttribute(name),
        value: input.value,
      }
    : input;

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

let last: { form: HTMLFormElement | null; at: number } | undefined;

// Clicks and keys, never `submit`: a page's script can fire a trusted one with `requestSubmit`.
function onSubmit(event: Event) {
  if (!event.isTrusted) return;
  const form = submittedForm(event);
  if (form === undefined) return;
  // The first report is kept: a page's handler may rewrite the password before the next.
  if (last && last.form === form && Date.now() - last.at < REPEAT_MS) return;
  const inputs = allInputs().filter((i) => i.form === form && isDisplayed(i));
  const found = submission(inputs.map(asTyped));
  if (!found) return;
  last = { form, at: Date.now() };
  void browser.runtime.sendMessage({ type: 'submitted', ...found });
}

function remember(event: Event) {
  const target = actedOn(event);
  if (target instanceof HTMLInputElement && target.type === 'password') passwords.add(target);
}

/** The save prompt, at the top right of the tab. */
function prompts() {
  let prompt: Overlay | undefined;
  const at = (height: number) => prompt?.place({ top: 12, right: 12, width: 320, height });
  const close = () => {
    prompt?.remove();
    prompt = undefined;
  };
  const show = () => {
    close();
    prompt = overlay(browser.runtime.getURL('/prompt.html'), 'Sarout');
    at(150);
  };
  browser.runtime.onMessage.addListener((message: { type: string; height?: number }) => {
    if (message.type === 'prompt_show') show();
    else if (message.type === 'prompt_close') close();
    else if (message.type === 'prompt_height' && message.height) at(message.height);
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
    for (const type of ['click', 'keydown']) document.addEventListener(type, onSubmit, true);
    // Before the user can press a button that reveals it.
    document.addEventListener('focusin', remember, true);
    inlineMenu();
    if (window === window.top) prompts();
  },
});
