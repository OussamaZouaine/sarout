import { invoke } from '@tauri-apps/api/core';
import { type Ref, useState } from 'react';
import { Button } from '@/components/ui/button';
import { when } from './ItemDetail';
import type { ItemSummary } from './items';
import { Monogram } from './Monogram';

export function UnreadableItem({
  item,
  titleRef,
  onDeleted,
  onError,
}: {
  item: ItemSummary;
  titleRef: Ref<HTMLHeadingElement>;
  onDeleted: () => void;
  onError: (message: string) => void;
}) {
  const [confirmDelete, setConfirmDelete] = useState(false);

  return (
    <article aria-labelledby="detail-title" className="flex flex-col gap-6">
      <header className="flex items-center gap-4">
        <Monogram kind={item.kind} title="" className="size-12" />
        <h2
          id="detail-title"
          ref={titleRef}
          tabIndex={-1}
          className="font-heading text-2xl font-semibold tracking-tight outline-none"
        >
          Unreadable item
        </h2>
      </header>
      <div className="flex flex-col gap-2 text-sm">
        <p>
          Sarout can’t open this item. It is damaged, or a newer version of Sarout saved it. Your other
          items are not affected.
        </p>
        <p>
          If you use a newer version on another PC, update this one before you delete anything. Deleting
          can’t be undone.
        </p>
      </div>
      <Button
        variant="destructive"
        className="self-start"
        onBlur={() => setConfirmDelete(false)}
        onClick={() =>
          confirmDelete
            ? invoke('delete_item', { id: item.id }).then(onDeleted, (e: unknown) => onError(String(e)))
            : setConfirmDelete(true)
        }
      >
        {confirmDelete ? 'Confirm delete' : 'Delete'}
      </Button>
      <footer className="text-xs text-muted-foreground">
        {item.updated_at > 0 && <>Edited {when.format(item.updated_at)} · </>}
        <span className="select-text">ID {item.id}</span>
      </footer>
    </article>
  );
}
