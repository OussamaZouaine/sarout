// The open inline menus: a port to the field's page, and the messages of the menu's own frame.

import type { Browser } from 'wxt/browser';

import { type Ask, getLogin } from './logins';
import { type Expire, type Kind, type View, view } from './menu';
import type { Store } from './save';

interface Session {
  port: Browser.runtime.Port;
  tab: number;
  origin: string;
  kind: Kind;
  maxLength?: number;
  view: View;
  /** The login the user picked, or the generated password they accepted. */
  chosen?: { item_id?: string };
}

export interface MenuRequest {
  type: 'menu_get' | 'menu_pick' | 'menu_use' | 'menu_again' | 'menu_size' | 'menu_close';
  token: string;
  item_id?: string;
  height?: number;
}

export function menuSessions(store: Store, ask: Ask, expire: Expire) {
  const sessions = new Map<string, Session>();

  async function fill(token: string, session: Session) {
    const { port, origin, chosen, view: shown } = session;
    if (!chosen) return;
    if (shown.state === 'generate') {
      return port.postMessage({ type: 'fill', password: shown.password });
    }
    const login = await getLogin(origin, chosen.item_id ?? '', ask);
    // A closed port throws, and the page may have gone while the app answered.
    if (!sessions.has(token)) return;
    port.postMessage('error' in login ? { type: 'close' } : { type: 'fill', ...login });
  }

  return {
    /** `sender.origin` is the browser's word for the frame the menu is in. */
    connect(port: Browser.runtime.Port) {
      const tab = port.sender?.tab?.id;
      const origin = (port.sender as { origin?: string } | undefined)?.origin;
      if (port.name !== 'menu' || tab === undefined || !origin?.startsWith('https://')) {
        return port.disconnect();
      }
      const token = crypto.randomUUID();
      let closed = false;
      port.onDisconnect.addListener(() => {
        closed = true;
        sessions.delete(token);
      });
      port.onMessage.addListener((raw: unknown) => {
        const message = raw as { type: string; kind?: Kind; maxLength?: number };
        const session = sessions.get(token);
        if (message.type === 'want') return void (session && fill(token, session));
        if (message.type !== 'open') return;
        const kind = message.kind === 'signup' ? 'signup' : 'login';
        const { maxLength } = message;
        void view(store, ask, tab, origin, kind, { maxLength, expire }).then((shown) => {
          if (closed) return;
          if (!shown) return port.postMessage({ type: 'none' });
          sessions.set(token, { port, tab, origin, kind, maxLength, view: shown });
          port.postMessage({ type: 'open', token });
        });
      });
    },

    /** A message from `menu.html` in `tab`. */
    async onMenu({ type, token, item_id, height }: MenuRequest, tab: number) {
      const session = sessions.get(token);
      if (!session || session.tab !== tab) return null;
      const { port, view: shown } = session;
      if (type === 'menu_get') return shown;
      if (type === 'menu_size') port.postMessage({ type: 'size', height });
      if (type === 'menu_close') port.postMessage({ type: 'close' });
      const picked = shown.state === 'logins' && shown.logins.some((l) => l.item_id === item_id);
      if ((type === 'menu_pick' && picked) || (type === 'menu_use' && shown.state === 'generate')) {
        session.chosen = { item_id };
        port.postMessage({ type: 'chosen' });
      }
      if (type === 'menu_again' && shown.state === 'generate') {
        const next = await view(store, ask, tab, session.origin, session.kind, {
          maxLength: session.maxLength,
          again: true,
          expire,
        });
        if (next) session.view = next;
        return next;
      }
      return undefined;
    },
  };
}
