import { type Icon, IconCheck } from '@tabler/icons-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';

type Props = {
  label: string;
  what: string;
  icon: Icon;
  copy: () => Promise<unknown>;
  onError: (message: string) => void;
  disabled?: boolean;
};

export function CopyButton({ label, what, icon: CopyIcon, copy, onError, disabled }: Props) {
  // A count, not a flag, so a second copy restarts the check mark's timer.
  const [copies, setCopies] = useState(0);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (copies === 0) return;
    setShown(true);
    const timer = setTimeout(() => setShown(false), 2000);
    return () => clearTimeout(timer);
  }, [copies]);

  // Returning the promise keeps the ui-sdk Button pending until the backend answers.
  function onClick() {
    return copy().then(
      () => setCopies((n) => n + 1),
      (e: unknown) => onError(String(e)),
    );
  }

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="icon"
        aria-label={label}
        title={label}
        disabled={disabled}
        onClick={onClick}
      >
        {shown ? <IconCheck aria-hidden /> : <CopyIcon aria-hidden />}
      </Button>
      <span role="status" className="sr-only">
        {shown ? `${what} copied. The clipboard clears in 30 seconds.` : ''}
      </span>
    </>
  );
}
