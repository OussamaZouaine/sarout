import { invoke } from '@tauri-apps/api/core';
import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';

function App() {
  const [exists, setExists] = useState<boolean | null>(null);

  useEffect(() => {
    invoke<boolean>('vault_exists').then(setExists);
  }, []);

  return (
    <main>
      <h1>Sarout</h1>
      <p>{exists === null ? 'Checking…' : exists ? 'A vault exists.' : 'No vault yet.'}</p>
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
