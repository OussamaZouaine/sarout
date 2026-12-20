import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';

type Step = { kind: 'form' } | { kind: 'creating' } | { kind: 'kit'; kit: string };

export function Onboarding({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState<Step>({ kind: 'form' });
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const kitTitle = useRef<HTMLHeadingElement>(null);

  // The focused submit button disappears with the form; move focus so screen readers announce the kit.
  useEffect(() => {
    if (step.kind === 'kit') kitTitle.current?.focus();
  }, [step.kind]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    // The length rule lives in sarout-core and fails before the KDF runs, so it isn't repeated here.
    if (password !== confirm) {
      setError("The passwords don't match.");
      return;
    }
    setError(null);
    setStep({ kind: 'creating' });
    try {
      const kit = await invoke<string>('create_vault', { password });
      setPassword('');
      setConfirm('');
      setStep({ kind: 'kit', kit });
    } catch (e) {
      setError(String(e));
      setStep({ kind: 'form' });
    }
  }

  if (step.kind === 'kit') {
    return (
      <section aria-labelledby="kit-title">
        <h2 id="kit-title" ref={kitTitle} tabIndex={-1}>
          Your emergency kit
        </h2>
        <p>Your Secret Key is:</p>
        <p className="kit">{step.kit}</p>
        <p>
          Write it down and keep it somewhere safe. Opening this vault on another device needs it and
          your master password, and Sarout can't recover either.
        </p>
        <label>
          <input type="checkbox" checked={saved} onChange={(e) => setSaved(e.target.checked)} />{' '}
          I've saved my Secret Key somewhere safe
        </label>
        {error && <p role="alert">{error}</p>}
        <button
          type="button"
          disabled={!saved}
          onClick={() =>
            invoke('confirm_kit_saved')
              .then(onDone)
              .catch((e: unknown) => setError(String(e)))
          }
        >
          Continue
        </button>
      </section>
    );
  }

  const creating = step.kind === 'creating';
  return (
    <form onSubmit={submit} aria-labelledby="create-title">
      <h2 id="create-title">Create your vault</h2>
      <label>
        Master password
        <input
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          disabled={creating}
          required
        />
      </label>
      <label>
        Repeat master password
        <input
          type="password"
          autoComplete="new-password"
          value={confirm}
          onChange={(e) => setConfirm(e.target.value)}
          disabled={creating}
          required
        />
      </label>
      {error && <p role="alert">{error}</p>}
      <button type="submit" disabled={creating}>
        {creating ? 'Creating…' : 'Create vault'}
      </button>
    </form>
  );
}
