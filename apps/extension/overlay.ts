// An extension page shown on top of a web page: in an iframe, so the page's scripts can't read
// it, inside a closed shadow root, so they can't find it.

const HOST_STYLE = [
  'all: initial',
  'display: block',
  'position: fixed',
  'margin: 0',
  'padding: 0',
  'border: 0',
  'z-index: 2147483647',
  'border-radius: 12px',
  'overflow: hidden',
  'box-shadow: 0 8px 32px rgb(0 0 0 / 0.3)',
]
  .map((rule) => `${rule} !important`)
  .join(';');

/** `parent`: a modal dialog leaves everything outside it inert. */
export function overlay(url: string, title: string, parent: Element = document.documentElement) {
  const host = document.createElement('div');
  host.style.cssText = HOST_STYLE;
  const frame = document.createElement('iframe');
  frame.src = url;
  frame.title = title;
  frame.style.cssText = 'display: block; border: 0; width: 100%; height: 100%';
  host.attachShadow({ mode: 'closed' }).append(frame);
  // The top layer: above anything the page stacks with z-index.
  host.popover = 'manual';
  parent.append(host);
  host.showPopover();

  return {
    host,
    frame,
    /** In viewport pixels; `right` is used when `left` is left out. */
    place(box: { top: number; left?: number; right?: number; width: number; height: number }) {
      for (const [name, value] of Object.entries(box)) {
        host.style.setProperty(name, `${value}px`, 'important');
      }
    },
    remove: () => host.remove(),
  };
}

export type Overlay = ReturnType<typeof overlay>;
