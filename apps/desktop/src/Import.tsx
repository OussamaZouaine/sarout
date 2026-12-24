import { IconAlertTriangle, IconCheck } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';

// Mirrors `import::Preview`.
type Preview = { file: string; new: number; already_saved: number; no_password: number };

type Step =
  | { kind: 'choose' }
  | { kind: 'confirm'; preview: Preview }
  | { kind: 'done'; added: number; deleted: boolean };

const logins = (n: number) => `${n} ${n === 1 ? 'login' : 'logins'}`;

export function Import({ onImported }: { onImported: () => void }) {
  const [step, setStep] = useState<Step>({ kind: 'choose' });
  const [error, setError] = useState<string | null>(null);

  // Leaving Settings drops the passwords the backend is holding.
  useEffect(() => () => void invoke('cancel_import'), []);

  // Returning the promise keeps the ui-sdk Button pending until the backend answers.
  function run<T>(command: string, then: (result: T) => void) {
    setError(null);
    return invoke<T>(command).then(then, (e: unknown) => {
      setError(String(e));
      // The backend drops the file when reading or importing fails; a failed delete keeps it.
      if (command !== 'delete_import_file') {
        setStep((s) => (s.kind === 'confirm' ? { kind: 'choose' } : s));
      }
    });
  }

  const choose = () =>
    run<Preview | null>('choose_import', (preview) => {
      if (preview) setStep({ kind: 'confirm', preview });
    });

  return (
    <section aria-labelledby="import-title" className="flex flex-col gap-4 border-t pt-8">
      <div>
        <h3 id="import-title" className="font-heading text-base font-semibold">
          Import passwords
        </h3>
        <p className="text-sm text-muted-foreground">
          Export a CSV file from your browser, then choose it here.
        </p>
        <ul className="mt-2 text-sm text-muted-foreground">
          <li>Chrome, Brave: Password Manager → Settings → Export passwords</li>
          <li>Edge: Settings → Passwords → ⋯ → Export passwords</li>
          <li>Firefox: Passwords → ⋯ → Export passwords</li>
        </ul>
      </div>

      {step.kind === 'confirm' ? (
        <div role="group" aria-label="Import" className="flex flex-col gap-3 rounded-2xl bg-muted p-4">
          <p className="text-sm font-medium break-all">{step.preview.file}</p>
          <p role="status" className="text-sm text-muted-foreground">
            {step.preview.new} new · {step.preview.already_saved} already saved or repeated ·{' '}
            {step.preview.no_password} without a password
          </p>
          {step.preview.new === 0 && (
            <p className="text-sm">
              There is nothing to import. The file still holds your passwords in plain text.
            </p>
          )}
          <div className="flex gap-2">
            {step.preview.new === 0 ? (
              <Button
                variant="destructive"
                onClick={() =>
                  run('delete_import_file', () =>
                    setStep({ kind: 'done', added: 0, deleted: true }),
                  )
                }
              >
                Delete the file
              </Button>
            ) : (
              <Button
                autoFocus
                onClick={() =>
                  run<number>('run_import', (added) => {
                    setStep({ kind: 'done', added, deleted: false });
                    onImported();
                  })
                }
              >
                Import {logins(step.preview.new)}
              </Button>
            )}
            <Button
              variant="outline"
              onClick={() => run('cancel_import', () => setStep({ kind: 'choose' }))}
            >
              Cancel
            </Button>
          </div>
        </div>
      ) : (
        <Button variant="outline" className="self-start" onClick={choose}>
          Choose CSV file…
        </Button>
      )}

      {step.kind === 'done' && (
        <Alert>
          <IconCheck />
          <AlertDescription className="flex flex-col items-start gap-2">
            {step.added > 0 && <span>{logins(step.added)} imported.</span>}
            {step.deleted ? (
              <span>The CSV file is deleted.</span>
            ) : (
              <>
                <span>The CSV file still holds your passwords in plain text.</span>
                <Button
                  size="sm"
                  variant="destructive"
                  onClick={() =>
                    run('delete_import_file', () => setStep({ ...step, deleted: true }))
                  }
                >
                  Delete the file
                </Button>
              </>
            )}
          </AlertDescription>
        </Alert>
      )}

      {error && (
        <Alert variant="destructive">
          <IconAlertTriangle />
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
    </section>
  );
}
