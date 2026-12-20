import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Spinner } from '@/components/ui/spinner';
import { Logo } from './Logo';
import { Onboarding } from './Onboarding';
import './index.css';

// The theme's dark tokens hang off a .dark class, not the media query, so follow the OS here.
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
const applyTheme = () => document.documentElement.classList.toggle('dark', darkQuery.matches);
applyTheme();
darkQuery.addEventListener('change', applyTheme);

function App() {
  const [exists, setExists] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<boolean>('vault_exists')
      .then(setExists)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  let body;
  if (error) {
    body = (
      <Alert variant="destructive" className="max-w-md">
        <IconAlertTriangle />
        <AlertTitle>Could not check the vault</AlertTitle>
        <AlertDescription>{error}</AlertDescription>
      </Alert>
    );
  } else if (exists === null) {
    body = <Spinner aria-label="Checking for a vault" />;
  } else if (exists) {
    body = <p className="text-muted-foreground">A vault exists.</p>;
  } else {
    body = <Onboarding onDone={() => setExists(true)} />;
  }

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

const root = document.getElementById('root');
if (!root) throw new Error('missing #root element');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
