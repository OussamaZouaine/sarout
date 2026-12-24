import { cn } from 'cn';
import { type ReactNode, useEffect, useRef } from 'react';
import { Button } from '@/components/ui/button';
import { chord } from './keys';

const GROUPS: [string, [string, string][]][] = [
  [
    'Everywhere',
    [
      ['Search', 'Ctrl+K'],
      ['New login', 'Ctrl+N'],
      ['New secure note', 'Ctrl+Shift+N'],
      ['All, Logins, Notes, Generated', 'Ctrl+1 … 4'],
      ['Settings', 'Ctrl+,'],
      ['Lock', 'Ctrl+L'],
      ['Back, close or clear', 'Esc'],
      ['This list', 'Ctrl+/'],
    ],
  ],
  [
    'Items',
    [
      ['Move through the list', '↑ ↓'],
      ['Open', 'Enter'],
      ['Edit', 'Ctrl+E'],
      ['Copy username', 'Ctrl+C'],
      ['Copy password', 'Ctrl+Shift+C'],
      ['Show or hide password', 'Ctrl+H'],
      ['Delete (press twice)', 'Del'],
    ],
  ],
  [
    'While editing',
    [
      ['Save', 'Ctrl+S'],
      ['Generate a password', 'Ctrl+G'],
    ],
  ],
];

export function Shortcuts({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
  }, []);

  return (
    // The native dialog traps focus, closes on Escape and gives focus back.
    <dialog
      ref={dialog}
      aria-labelledby="shortcuts-title"
      onClose={onClose}
      onKeyDown={(e) => {
        const pressed = chord(e.nativeEvent);
        if (pressed === 'Ctrl+/' || pressed === 'Ctrl+Shift+/') {
          e.preventDefault();
          e.stopPropagation();
          dialog.current?.close();
        }
      }}
      className="m-auto max-h-[85svh] w-full max-w-2xl overflow-y-auto rounded-3xl border bg-popover p-6 text-popover-foreground shadow-lg backdrop:bg-black/40"
    >
      <header className="mb-4 flex items-center justify-between">
        <h2 id="shortcuts-title" className="font-heading text-xl font-semibold">
          Keyboard shortcuts
        </h2>
        <Button variant="outline" onClick={() => dialog.current?.close()}>
          Close <Kbd>Esc</Kbd>
        </Button>
      </header>
      <div className="grid grid-cols-2 gap-x-8 gap-y-5">
        {GROUPS.map(([group, rows], at) => (
          <section key={group} className={at === 0 ? 'row-span-2' : undefined}>
            <h3 className="mb-1.5 font-heading text-sm font-semibold">{group}</h3>
            <dl className="flex flex-col gap-1.5 text-sm">
              {rows.map(([what, keys]) => (
                <div key={what} className="flex items-center justify-between gap-3">
                  <dt className="text-muted-foreground">{what}</dt>
                  <dd>
                    <Kbd>{keys}</Kbd>
                  </dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </dialog>
  );
}

export function Kbd({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <kbd
      className={cn(
        'rounded-md border bg-muted px-1.5 py-0.5 font-sans text-[11px] font-medium whitespace-nowrap text-muted-foreground',
        className,
      )}
    >
      {children}
    </kbd>
  );
}
