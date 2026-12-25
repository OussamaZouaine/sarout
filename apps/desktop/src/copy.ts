import { invoke } from '@tauri-apps/api/core';

/**
 * Handles a `copy` or `cut` of a secret in place of the browser, whose copy would stay in the
 * Win+V history and miss the 30 s clear.
 */
export function copySecret(
  e: Pick<ClipboardEvent, 'type' | 'target' | 'preventDefault'>,
  onCopied: () => void,
  onError: (message: string) => void,
) {
  const input = e.target instanceof HTMLInputElement ? e.target : null;
  const text = input
    ? input.value.slice(input.selectionStart ?? 0, input.selectionEnd ?? 0)
    : (window.getSelection()?.toString() ?? '');
  if (!text) return;
  e.preventDefault();
  invoke('copy_text', { text }).then(
    () => {
      // Deprecated, but the only way to delete a selection that Ctrl+Z can bring back.
      if (e.type === 'cut') document.execCommand('delete');
      onCopied();
    },
    (error: unknown) => onError(String(error)),
  );
}
