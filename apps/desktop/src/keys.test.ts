import { expect, test } from 'vitest';
import { chord, type Stroke } from './keys';

const press = (key: string, code: string, mods: Partial<Stroke> = {}) =>
  chord({ key, code, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...mods });

const ctrl = { ctrlKey: true };

test('letters follow the layout, or the physical key without Latin letters', () => {
  expect(press('z', 'Slash', ctrl)).toBe('Ctrl+Z');
  expect(press('-', 'Slash', ctrl)).toBe('Ctrl+-');
  expect(press('م', 'KeyL', ctrl)).toBe('Ctrl+L');
  expect(press('C', 'KeyC', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+C');
});

test('punctuation and digits', () => {
  expect(press(',', 'Comma', ctrl)).toBe('Ctrl+,');
  expect(press(',', 'KeyM', ctrl)).toBe('Ctrl+,');
  expect(press('?', 'Slash', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+/');
  expect(press('&', 'Digit1', ctrl)).toBe('Ctrl+1');
});

test('plain keys keep their name; AltGr is not a shortcut', () => {
  expect(press('Escape', 'Escape')).toBe('Escape');
  expect(press('@', 'Digit0', { ctrlKey: true, altKey: true })).toBeNull();
});
