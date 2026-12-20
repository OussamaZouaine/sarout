import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useState } from 'react';

const MIN_PASSWORD_CHARS = 8;

type Step = { kind: 'form' } | { kind: 'creating' } | { kind: 'kit'; kit: string };

export function Onboarding({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState<Step>({ kind: 'form' });
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    // Counts code points like the Rust check, not UTF-16 units.
    if ([...password].length < MIN_PASSWORD_CHARS) {
      setError(`Use at least ${MIN_PASSWORD_CHARS} characters.`);
      return;
    }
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
        <h2 id="kit-title">Your emergency kit</h2>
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
        <button type="button" disabled={!saved} onClick={onDone}>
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
