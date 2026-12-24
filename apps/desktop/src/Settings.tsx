import { IconAlertTriangle, IconCheck } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Field, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { Import } from './Import';
import { SaveKit } from './SaveKit';
import { Kbd } from './Shortcuts';

export function Settings({
  onClose,
  onImported,
  busy,
  onBusy,
}: {
  onClose: () => void;
  onImported: () => void;
  // While the password is changing, leaving would hide whether it worked.
  busy: boolean;
  onBusy: (busy: boolean) => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);

  return (
    <article aria-labelledby="settings-title" className="flex flex-col gap-8">
      <header className="flex items-center justify-between">
        <h2
          id="settings-title"
          ref={heading}
          tabIndex={-1}
          className="font-heading text-2xl font-semibold tracking-tight outline-none"
        >
          Settings
        </h2>
        <Button variant="outline" onClick={onClose} disabled={busy}>
          Close <Kbd>Esc</Kbd>
        </Button>
      </header>
      <WindowsHello busy={busy} setBusy={onBusy} />
      <Kit busy={busy} setBusy={onBusy} />
      <Import onImported={onImported} />
      <MasterPassword busy={busy} setBusy={onBusy} />
      <Backup />
    </article>
  );
}

function WindowsHello({ busy, setBusy }: { busy: boolean; setBusy: (busy: boolean) => void }) {
  const [status, setStatus] = useState<{ on: boolean; supported: boolean } | null>(null);
  const [password, setPassword] = useState('');
  const [haveKit, setHaveKit] = useState(false);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<{ on: boolean; supported: boolean }>('hello_status').then(setStatus, (e: unknown) =>
      setError(String(e)),
    );
  }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!status) return;
    setError(null);
    setWorking(true);
    setBusy(true);
    try {
      await invoke('set_hello', { current: password, on: !status.on });
      setStatus({ ...status, on: !status.on });
      setPassword('');
      setHaveKit(false);
    } catch (e) {
      setError(changeError(e).message);
    }
    setWorking(false);
    setBusy(false);
  }

  const usable = status && (status.on || status.supported);
  return (
    <section aria-labelledby="hello-title" className="flex flex-col gap-4 border-t pt-8">
      <div>
        <div className="flex items-center gap-2">
          <h3 id="hello-title" className="font-heading text-base font-semibold">
            Windows Hello
          </h3>
          {status && <span className="text-sm text-muted-foreground">{status.on ? 'On' : 'Off'}</span>}
        </div>
        <p className="text-sm text-muted-foreground">
          Also asks for your face, finger or PIN when unlocking. If Hello stops working, your
          emergency kit and master password still open the vault.
        </p>
      </div>
      {status && !usable && (
        <p className="text-sm">Set up Windows Hello in Windows Settings first, then come back.</p>
      )}
      {usable && (
        <form aria-labelledby="hello-title" onSubmit={submit} className="max-w-sm">
          <FieldGroup>
            <Field>
              <FieldLabel htmlFor="hello-password">Current master password</FieldLabel>
              <Input
                id="hello-password"
                type="password"
                autoComplete="current-password"
                value={password}
                onValueChange={setPassword}
                disabled={busy}
                aria-describedby={error ? 'hello-error' : undefined}
                required
              />
            </Field>
            {!status.on && (
              <Field orientation="horizontal">
                <Checkbox
                  id="hello-kit"
                  checked={haveKit}
                  onCheckedChange={(checked) => setHaveKit(checked === true)}
                  disabled={busy}
                />
                <FieldLabel htmlFor="hello-kit">I have my emergency kit</FieldLabel>
              </Field>
            )}
            {error && (
              <Alert variant="destructive" id="hello-error">
                <IconAlertTriangle />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}
            <Button type="submit" className="self-start" disabled={busy || (!status.on && !haveKit)}>
              {working && <Spinner data-icon="inline-start" aria-hidden />}
              {status.on ? 'Turn off Windows Hello' : 'Turn on Windows Hello'}
            </Button>
          </FieldGroup>
        </form>
      )}
      {!usable && error && (
        <Alert variant="destructive">
          <IconAlertTriangle />
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
    </section>
  );
}

function Kit({ busy, setBusy }: { busy: boolean; setBusy: (busy: boolean) => void }) {
  const [password, setPassword] = useState('');

  return (
    <section aria-labelledby="kit-title" className="flex flex-col gap-4 border-t pt-8">
      <div>
        <h3 id="kit-title" className="font-heading text-base font-semibold">
          Emergency kit
        </h3>
        <p className="text-sm text-muted-foreground">
          Your Secret Key and how to get back in, as a page to print.
        </p>
      </div>
      <form aria-labelledby="kit-title" onSubmit={(event) => event.preventDefault()} className="max-w-sm">
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="kit-password">Current master password</FieldLabel>
            <Input
              id="kit-password"
              type="password"
              autoComplete="current-password"
              value={password}
              onValueChange={setPassword}
              disabled={busy}
              required
            />
          </Field>
          <SaveKit password={password} disabled={busy} onSaved={() => setPassword('')} onBusy={setBusy} />
        </FieldGroup>
      </form>
    </section>
  );
}

function Backup() {
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Returning the promise keeps the ui-sdk Button pending while the dialog is open.
  function save() {
    setSavedTo(null);
    setError(null);
    const now = new Date();
    const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
      .map((n) => String(n).padStart(2, '0'))
      .join('-');
    return invoke<string | null>('save_backup', { name: `sarout-backup-${date}.db` }).then(
      setSavedTo,
      (e: unknown) => setError(String(e)),
    );
  }

  return (
    <section aria-labelledby="backup-title" className="flex flex-col gap-4 border-t pt-8">
      <div>
        <h3 id="backup-title" className="font-heading text-base font-semibold">
          Backup
        </h3>
        <p className="text-sm text-muted-foreground">
          Saves an encrypted copy of your vault. To open it you need your Secret Key and the master
          password you have today, so keep your emergency kit too.
        </p>
      </div>
      <Button variant="outline" className="self-start" onClick={save}>
        Save a backup…
      </Button>
      {savedTo && (
        <Alert>
          <IconCheck />
          <AlertDescription className="break-all">Backup saved to {savedTo}</AlertDescription>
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

type FieldName = 'current' | 'new' | 'repeat';

// Mirrors `session::ChangeError`; Tauri itself rejects with a plain string.
const changeError = (e: unknown) =>
  typeof e === 'string' ? { field: null, message: e } : (e as { field: FieldName | null; message: string });

function MasterPassword({ busy, setBusy }: { busy: boolean; setBusy: (busy: boolean) => void }) {
  const [values, setValues] = useState({ current: '', new: '', repeat: '' });
  // `busy` is shared with the other sections; only our own change relabels the button.
  const [changing, setChanging] = useState(false);
  const [done, setDone] = useState(false);
  const [error, setError] = useState<{ field: FieldName | null; message: string } | null>(null);
  const form = useRef<HTMLFormElement>(null);

  // Runs after `busy` clears too: the fields are disabled until then and can't take focus.
  useEffect(() => {
    if (busy || !(error || done)) return;
    const name = error?.field ?? 'current';
    const input = form.current?.querySelector<HTMLInputElement>(`#master-${name}`);
    input?.focus();
    input?.select();
  }, [busy, error, done]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setDone(false);
    setError(null);
    if (values.new !== values.repeat) {
      setError({ field: 'repeat', message: 'The passwords don’t match.' });
      return;
    }
    setBusy(true);
    setChanging(true);
    try {
      await invoke('change_password', { current: values.current, new: values.new });
      setValues({ current: '', new: '', repeat: '' });
      setDone(true);
    } catch (e) {
      setError(changeError(e));
    }
    setChanging(false);
    setBusy(false);
  }

  const field = (name: FieldName, label: string) => {
    const invalid = error?.field === name;
    return (
      <Field data-invalid={invalid ? true : undefined}>
        <FieldLabel htmlFor={`master-${name}`}>{label}</FieldLabel>
        <Input
          id={`master-${name}`}
          type="password"
          autoComplete={name === 'current' ? 'current-password' : 'new-password'}
          className={invalid ? 'shake' : undefined}
          value={values[name]}
          onValueChange={(value) => setValues((v) => ({ ...v, [name]: value }))}
          disabled={busy}
          aria-invalid={invalid ? true : undefined}
          aria-describedby={invalid && name !== 'repeat' ? 'master-error' : undefined}
          required
        />
        {invalid && name === 'repeat' && <FieldError>{error.message}</FieldError>}
      </Field>
    );
  };

  return (
    <section aria-labelledby="master-title" className="flex flex-col gap-4 border-t pt-8">
      <div>
        <h3 id="master-title" className="font-heading text-base font-semibold">
          Master password
        </h3>
        <p className="text-sm text-muted-foreground">
          Nobody can reset it, so pick one you’ll remember. Your Secret Key stays the same.
        </p>
      </div>
      <form ref={form} aria-labelledby="master-title" onSubmit={submit} className="max-w-sm">
        <FieldGroup>
          {field('current', 'Current master password')}
          {field('new', 'New master password')}
          {field('repeat', 'Repeat new master password')}
          {error && error.field !== 'repeat' && (
            <Alert variant="destructive" id="master-error">
              <IconAlertTriangle />
              <AlertDescription>{error.message}</AlertDescription>
            </Alert>
          )}
          {done && (
            <Alert>
              <IconCheck />
              <AlertDescription>Master password changed.</AlertDescription>
            </Alert>
          )}
          <Button type="submit" className="self-start" disabled={busy}>
            {changing && <Spinner data-icon="inline-start" aria-hidden />}
            {changing ? 'Changing…' : 'Change password'}
          </Button>
        </FieldGroup>
      </form>
    </section>
  );
}
