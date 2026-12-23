// The inline menu's side in the page: when it opens, where, and what gets filled. A port ties
// each menu to the document that opened it, so a login can't reach the page that replaced it.
// Rules: docs/FILL.md ("Inline menu").

import { browser } from 'wxt/browser';

import {
  actedOn,
  allInputs,
  elementAt,
  fillField,
  findReachableFields,
  isDisplayed,
  isReachable,
  pick,
} from './fields';
import type { Kind } from './menu';
import { type Overlay, overlay } from './overlay';

type FromBackground =
  | { type: 'open'; token: string }
  | { type: 'none' }
  | { type: 'size'; height: number }
  | { type: 'chosen' }
  | { type: 'fill'; username?: string; password: string }
  | { type: 'close' };

const GAP = 4;

function kindOf(field: HTMLInputElement): Kind | undefined {
  if (!isDisplayed(field)) return undefined;
  const form = allInputs().filter((i) => i.form === field.form && isDisplayed(i));
  const { username, password, newPasswords } = pick(form);
  if (newPasswords.includes(field)) return field.value ? undefined : 'signup';
  if (field === password) return 'login';
  // Not on a signup form: a saved login has no business there.
  return field === username && (password || !newPasswords.length) ? 'login' : undefined;
}

/** The element around `element`, through shadow roots. */
const around = (element: Element): Element | null =>
  element.parentElement ?? (element.getRootNode() as Partial<ShadowRoot>).host ?? null;

function modalAround(field: Element) {
  for (let at: Element | null = field; at; at = around(at)) {
    if (at.matches('dialog:modal')) return at;
  }
  return undefined;
}

/** Whether the page has the menu where the user can see it: a click on it was really meant. */
function inSight(host: HTMLElement) {
  if (!host.checkVisibility({ visibilityProperty: true })) return false;
  let opacity = 1;
  for (let at: Element | null = host; at; at = around(at)) {
    opacity *= Number(getComputedStyle(at).opacity);
  }
  // The middle of the part inside the frame: a small frame cuts the menu off.
  const { left, right, top, bottom } = host.getBoundingClientRect();
  const hit = elementAt(
    (Math.max(left, 0) + Math.min(right, innerWidth)) / 2,
    (Math.max(top, 0) + Math.min(bottom, innerHeight)) / 2,
  );
  // `elementAt` goes on into the menu's own shadow root.
  return opacity >= 0.9 && !!hit && (hit === host || around(hit) === host);
}

export function inlineMenu() {
  let open: { field: HTMLInputElement; close: () => void; focus: () => void } | undefined;

  function show(field: HTMLInputElement, kind: Kind, focus: boolean) {
    open?.close();
    const port = browser.runtime.connect({ name: 'menu' });
    let menu: Overlay | undefined;
    let chosen = false;
    let wantFocus = focus;

    // A page that swaps its view takes the field along without any event to close on.
    const gone = new IntersectionObserver((entries) => {
      if (entries.at(-1)?.isIntersecting === false) close();
    });
    gone.observe(field);
    const hide = () => {
      gone.disconnect();
      menu?.remove();
      menu = undefined;
    };
    const close = () => {
      hide();
      port.disconnect();
      if (open === mine) open = undefined;
    };
    const place = (height: number) => {
      const box = field.getBoundingClientRect();
      const width = Math.min(Math.max(box.width, 260), 360);
      const below = box.bottom + GAP;
      const above = box.top - GAP - height;
      const fits = below + height <= innerHeight || above < 0;
      menu?.place({
        top: fits ? below : above,
        left: Math.max(0, Math.min(box.left, innerWidth - width)),
        width,
        height,
      });
    };
    const focusMenu = () => {
      wantFocus = !menu;
      // Later: Firefox ignores it while the key press is still being handled.
      setTimeout(() => menu?.frame.focus());
    };
    const mine = { field, close, focus: focusMenu };
    open = mine;
    port.onDisconnect.addListener(close);

    port.onMessage.addListener((raw: unknown) => {
      const message = raw as FromBackground;
      if (message.type === 'open') {
        const url = browser.runtime.getURL(`/menu.html#${message.token}`);
        menu = overlay(url, 'Sarout', modalAround(field));
        // No height until the page says how tall it is.
        place(0);
        if (wantFocus) menu.frame.addEventListener('load', focusMenu, { once: true });
      } else if (message.type === 'size') {
        place(message.height);
      } else if (message.type === 'chosen') {
        // A double click picks twice.
        if (chosen) return;
        if (!menu || !inSight(menu.host)) return close();
        chosen = true;
        hide();
        // Filling scrolls the page, which must not close the menu's port under it.
        if (open === mine) open = undefined;
        // Before the password is asked for: it should not reach a page that has no use for it.
        void isReachable(field).then((ok) =>
          ok && isDisplayed(field) ? port.postMessage({ type: 'want' }) : close(),
        );
      } else if (message.type === 'fill') {
        if (chosen) void fill(field, kind, message);
        close();
      } else {
        close();
        if (message.type === 'close') field.focus();
      }
    });
    const maxLength = field.maxLength >= 4 ? field.maxLength : undefined;
    port.postMessage({ type: 'open', kind, maxLength });
  }

  function onAct(event: Event) {
    if (!event.isTrusted) return;
    const target = actedOn(event);
    if (event instanceof KeyboardEvent) {
      if (['Escape', 'Tab', 'Enter'].includes(event.key)) return void open?.close();
      if (event.key !== 'ArrowDown') return;
      if (open && target === open.field) {
        event.preventDefault();
        return open.focus();
      }
    }
    if (!(target instanceof HTMLInputElement)) return;
    const kind = kindOf(target);
    if (kind) show(target, kind, event.type === 'keydown');
  }

  document.addEventListener('click', onAct, true);
  document.addEventListener('keydown', onAct, true);
  document.addEventListener(
    'pointerdown',
    (event) => {
      // Events from inside the menu never reach this document; its host does.
      if (open && event.composedPath()[0] !== open.field) open.close();
    },
    true,
  );
  // Rather than chase the field around the page.
  for (const type of ['scroll', 'resize']) window.addEventListener(type, () => open?.close(), true);
}

async function fill(
  field: HTMLInputElement,
  kind: Kind,
  login: { username?: string; password: string },
) {
  if (kind === 'signup') {
    const form = allInputs().filter((i) => i.form === field.form && isDisplayed(i));
    for (const input of pick(form).newPasswords) {
      if (input.type === 'password' && (await isReachable(input))) fillField(input, login.password);
    }
    return;
  }
  const { username, password } = await findReachableFields((i) => i.form === field.form);
  fillField(username, login.username ?? '');
  if (password?.type === 'password') fillField(password, login.password);
}
