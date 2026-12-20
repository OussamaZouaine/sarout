import { IconAlertTriangle } from '@tabler/icons-react';
import { Channel, invoke } from '@tauri-apps/api/core';
import { StrictMode, useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Spinner } from '@/components/ui/spinner';
import { Logo } from './Logo';
import { EmergencyKit } from './EmergencyKit';
import { Gate } from './Gate';
import { Onboarding } from './Onboarding';
import { Unlock } from './Unlock';
import { Vault } from './Vault';
import './index.css';

// The theme's dark tokens hang off a .dark class, not the media query, so follow the OS here.
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
const applyTheme = () => document.documentElement.classList.toggle('dark', darkQuery.matches);
applyTheme();
darkQuery.addEventListener('change', applyTheme);

// Mirrors `autolock::Reason`.
type LockReason = 'idle' | 'session_locked' | 'suspend' | 'tray' | 'closed';

const LOCK_NOTICES: Record<LockReason, string> = {
  idle: 'Locked after a period of inactivity.',
  session_locked: 'Locked because Windows was locked.',
  suspend: 'Locked because the computer went to sleep.',
  tray: 'Locked from the tray.',
  closed: 'Locked when the window was closed.',
};

type Screen =
  | { kind: 'loading' }
  | { kind: 'error'; message: string }
  | { kind: 'onboarding' }
  | { kind: 'locked'; reason?: LockReason }
  | { kind: 'kit'; kit: string }
  | { kind: 'unlocked' };

function App() {
  const [screen, setScreen] = useState<Screen>({ kind: 'loading' });
  const locks = useRef(0);

  useEffect(() => {
    // The backend locks on its own (idle, Windows lock, sleep) and reports it here, so the UI drops
    // whatever item it shows.
    const onLocked = new Channel<LockReason>();
    onLocked.onmessage = (reason) => {
      locks.current += 1;
      setScreen({ kind: 'locked', reason });
    };
    // A page reload (F5) restarts the UI on a locked screen while the backend may still hold the
    // unlocked vault, so lock first to make the two agree.
    invoke('lock')
      .then(() => invoke('watch_lock', { onLocked }))
      .then(() => invoke<boolean>('vault_exists'))
      .then((exists) => setScreen({ kind: exists ? 'locked' : 'onboarding' }))
      .catch((e: unknown) => setScreen({ kind: 'error', message: String(e) }));
  }, []);

  const unlocked = () => setScreen({ kind: 'unlocked' });
  // The unlock reply and a lock notice travel separately, so a reply can arrive after the notice of
  // a lock that came later; it must not open the vault screen over a locked backend.
  const seenLocks = locks.current;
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
      body = <Onboarding onDone={unlocked} />;
      break;
    case 'locked':
      body = (
        <Unlock
          notice={screen.reason && LOCK_NOTICES[screen.reason]}
          onUnlocked={(kit) => {
            if (seenLocks !== locks.current) return;
            setScreen(kit ? { kind: 'kit', kit } : { kind: 'unlocked' });
          }}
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

  if (screen.kind === 'unlocked') {
    return (
      <main className="flex min-h-svh flex-col items-center justify-center gap-6 bg-background p-6 text-foreground">
        <h1 className="flex items-center gap-2 font-heading text-2xl font-semibold">
          <Logo className="size-8" />
          Sarout
        </h1>
        {body}
      </main>
    );
  }
  return <Gate>{body}</Gate>;
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root element');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
