import { IconRefresh } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Field, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Secret } from './Secret';

// Mirrors core's `GeneratorOptions` (`#[serde(tag = "kind")]`).
type Options =
  | {
      kind: 'characters';
      length: number;
      upper: boolean;
      lower: boolean;
      digits: boolean;
      symbols: boolean;
      exclude_lookalikes: boolean;
    }
  | { kind: 'passphrase'; words: number; separator: string; capitalize: boolean };

const CHARACTERS: Options = {
  kind: 'characters',
  length: 20,
  upper: true,
  lower: true,
  digits: true,
  symbols: true,
  exclude_lookalikes: true,
};
const PASSPHRASE: Options = { kind: 'passphrase', words: 5, separator: '-', capitalize: false };

const CHARACTER_SETS = [
  ['upper', 'A–Z'],
  ['lower', 'a–z'],
  ['digits', '0–9'],
  ['symbols', '!#$%'],
  ['exclude_lookalikes', 'No look-alikes (0 O 1 l I)'],
] as const;

const DRAFTS = { length: '20', words: '5', separator: '-' };

const isWholeNumber = (text: string) => /^\d+$/.test(text.trim());

export function Generator({ onUse }: { onUse: (password: string) => void }) {
  const [options, setOptions] = useState<Options>(CHARACTERS);
  // What the user typed; it reaches `options` only once it is a whole number, so the command never
  // gets text serde can't parse into a usize, and core gives the range errors.
  const [draft, setDraft] = useState(DRAFTS);
  const [round, setRound] = useState(0);
  const [value, setValue] = useState('');
  const [pending, setPending] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const numberText = options.kind === 'characters' ? draft.length : draft.words;
  const invalidNumber = !isWholeNumber(numberText);

  useEffect(() => {
    if (invalidNumber) return;
    let stale = false;
    setPending(true);
    invoke<string>('generate_password', { options })
      .then((v) => {
        if (stale) return;
        setValue(v);
        setError(null);
      })
      .catch((e: unknown) => {
        if (stale) return;
        setValue('');
        setError(String(e));
      })
      .finally(() => !stale && setPending(false));
    return () => {
      stale = true;
    };
  }, [options, round, invalidNumber]);

  function set(change: Partial<Options>) {
    setOptions((o) => ({ ...o, ...change }) as Options);
  }

  function setNumber(key: 'length' | 'words', text: string) {
    setDraft((d) => ({ ...d, [key]: text }));
    if (isWholeNumber(text)) set({ [key]: Number(text) });
  }

  const shown = invalidNumber ? '' : value;
  const shownError = invalidNumber ? 'Enter a whole number.' : error;

  return (
    <div
      role="group"
      aria-label="Password generator"
      className="flex flex-col gap-3 rounded-2xl bg-muted p-3"
      // The panel sits inside the item form: Enter in one of its fields must not save the item.
      onKeyDown={(e) => {
        if (e.key === 'Enter' && e.target instanceof HTMLInputElement) e.preventDefault();
      }}
    >
      <div className="flex gap-2">
        {(
          [
            ['characters', 'Characters', CHARACTERS],
            ['passphrase', 'Passphrase', PASSPHRASE],
          ] as const
        ).map(([kind, label, defaults]) => (
          <Button
            key={kind}
            type="button"
            size="sm"
            variant={options.kind === kind ? 'default' : 'outline'}
            aria-pressed={options.kind === kind}
            onClick={() => {
              if (options.kind === kind) return;
              setOptions(defaults);
              setDraft(DRAFTS);
            }}
          >
            {label}
          </Button>
        ))}
      </div>

      {options.kind === 'characters' ? (
        <>
          <Field orientation="horizontal">
            <FieldLabel htmlFor="gen-length">Length</FieldLabel>
            <Input
              id="gen-length"
              type="number"
              min={4}
              max={256}
              className="w-24"
              value={draft.length}
              onValueChange={(v) => setNumber('length', v)}
            />
          </Field>
          <div className="flex flex-wrap gap-x-4 gap-y-2">
            {CHARACTER_SETS.map(([key, label]) => (
              <Field key={key} orientation="horizontal" className="w-auto">
                <Checkbox
                  id={`gen-${key}`}
                  checked={options[key]}
                  onCheckedChange={(next) => set({ [key]: next === true })}
                />
                <FieldLabel htmlFor={`gen-${key}`}>{label}</FieldLabel>
              </Field>
            ))}
          </div>
        </>
      ) : (
        <div className="flex flex-wrap items-center gap-4">
          <Field orientation="horizontal" className="w-auto">
            <FieldLabel htmlFor="gen-words">Words</FieldLabel>
            <Input
              id="gen-words"
              type="number"
              min={3}
              max={20}
              className="w-20"
              value={draft.words}
              onValueChange={(v) => setNumber('words', v)}
            />
          </Field>
          <Field orientation="horizontal" className="w-auto">
            <FieldLabel htmlFor="gen-separator">Separator</FieldLabel>
            <Input
              id="gen-separator"
              className="w-14"
              maxLength={1}
              value={draft.separator}
              // Core takes exactly one char; an empty field means a space. The field keeps what was typed,
              // or maxLength would count the stand-in space and block the next character.
              onValueChange={(v) => {
                setDraft((d) => ({ ...d, separator: v }));
                set({ separator: v || ' ' });
              }}
            />
          </Field>
          <Field orientation="horizontal" className="w-auto">
            <Checkbox
              id="gen-capitalize"
              checked={options.capitalize}
              onCheckedChange={(next) => set({ capitalize: next === true })}
            />
            <FieldLabel htmlFor="gen-capitalize">Capitalize</FieldLabel>
          </Field>
        </div>
      )}

      <div className="flex items-center gap-2">
        <output
          aria-label="Generated password"
          // <output> is a live region by default; reading every regenerated password aloud is noise.
          aria-live="off"
          className="min-w-0 flex-1 rounded-xl bg-background px-3 py-2 text-sm"
        >
          {shown ? <Secret value={shown} /> : '—'}
        </output>
        <Button
          type="button"
          variant="outline"
          size="icon"
          aria-label="Generate another"
          onClick={() => setRound((r) => r + 1)}
        >
          <IconRefresh aria-hidden />
        </Button>
        <Button type="button" disabled={!shown || pending} onClick={() => onUse(shown)}>
          Use
        </Button>
      </div>
      {shownError && <FieldError>{shownError}</FieldError>}
    </div>
  );
}
