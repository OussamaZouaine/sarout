import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { StrictMode, useCallback, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Spinner } from '@/components/ui/spinner';
import { EmergencyKit } from './EmergencyKit';
import { Gate } from './Gate';
import { blockBrowserKeys } from './keys';
import { Onboarding } from './Onboarding';
import { Recover } from './Recover';
import { Unlock } from './Unlock';
import { Vault } from './Vault';
import './index.css';

window.addEventListener('keydown', blockBrowserKeys);

// The theme's dark tokens hang off a .dark class, not the media query, so follow the OS here.
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
const applyTheme = () => document.documentElement.classList.toggle('dark', darkQuery.matches);
applyTheme();
darkQuery.addEventListener('change', applyTheme);

// Mirrors `autolock::Reason`.
type LockReason = 'idle' | 'session_locked' | 'suspend' | 'tray' | 'closed' | 'browser';

const LOCK_NOTICES: Record<LockReason, string> = {
  idle: 'Locked after a period of inactivity.',
  session_locked: 'Locked because Windows was locked.',
  suspend: 'Locked because the computer went to sleep.',
  tray: 'Locked from the tray.',
  closed: 'Locked when the window was closed.',
  browser: 'Locked from the browser extension.',
};

type Screen =
  | { kind: 'loading' }
  | { kind: 'error'; message: string }
  | { kind: 'onboarding' }
  | { kind: 'locked'; reason?: LockReason }
  | { kind: 'recover'; reason?: LockReason; chosen?: boolean }
  | { kind: 'kit'; kit: string }
  | { kind: 'unlocked' };

function App() {
  const [screen, setScreen] = useState<Screen>({ kind: 'loading' });

  const start = useCallback(() => {
    // Every lock destroys this window and opens a new one, which starts here. A page reload (F5)
    // does too while the backend may still hold the unlocked vault, so lock first.
    invoke('lock')
      .then(async () => {
        if (!(await invoke<boolean>('vault_exists'))) return setScreen({ kind: 'onboarding' });
        const reason = await invoke<LockReason | null>('lock_reason');
        const kind = (await invoke<boolean>('needs_secret_key')) ? 'recover' : 'locked';
        setScreen({ kind, reason: reason ?? undefined });
      })
      .catch((e: unknown) => setScreen({ kind: 'error', message: String(e) }));
  }, []);
  useEffect(start, [start]);

  const unlocked = () => setScreen({ kind: 'unlocked' });
  let body;
  switch (screen.kind) {
    case 'error':
      body = (
        <Alert variant="destructive">
          <IconAlertTriangle />
          <AlertTitle>Could not check the vault</AlertTitle>
          <AlertDescription>{screen.message}</AlertDescription>
        </Alert>
      );
      break;
    case 'loading':
      body = <Spinner aria-label="Checking for a vault" className="self-center" />;
      break;
    case 'onboarding':
      // create_vault keeps the new vault unlocked, so onboarding ends in the vault.
      body = <Onboarding onDone={unlocked} onRestored={start} />;
      break;
    case 'locked':
      body = (
        <Unlock
          notice={screen.reason && LOCK_NOTICES[screen.reason]}
          onUnlocked={(kit) => setScreen(kit ? { kind: 'kit', kit } : { kind: 'unlocked' })}
          onUseKit={() => setScreen({ kind: 'recover', chosen: true })}
        />
      );
      break;
    case 'recover':
      body = (
        <Recover
          notice={screen.reason && LOCK_NOTICES[screen.reason]}
          onUnlocked={unlocked}
          onBack={screen.chosen ? () => setScreen({ kind: 'locked' }) : undefined}
        />
      );
      break;
    case 'kit':
      body = <EmergencyKit kit={screen.kit} onDone={unlocked} />;
      break;
    case 'unlocked':
      body = <Vault onLocked={() => setScreen({ kind: 'locked' })} />;
      break;
  }

  return screen.kind === 'unlocked' ? body : <Gate>{body}</Gate>;
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root element');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
