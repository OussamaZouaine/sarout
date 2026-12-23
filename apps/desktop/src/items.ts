// Mirrors `ItemData` and `ItemSummary` from the Rust side. Unknown fields written by a newer
// version are kept on the loaded object and sent back unchanged when saving.
export type Login = {
  type: 'login';
  title: string;
  urls: string[];
  username: string;
  password: string;
  totp: string | null;
  notes: string;
  password_history: { password: string; changed_at: number }[];
  created_at: number;
};

export type Note = {
  type: 'note';
  title: string;
  notes: string;
  created_at: number;
};

// A password made for a site's signup form. `title` is the site.
export type Generated = {
  type: 'generated';
  title: string;
  password: string;
  created_at: number;
};

/** The types with a form. */
export type Editable = Login | Note;

export type ItemData = Editable | Generated;

export type ItemSummary = {
  id: string;
  // 'unreadable': the row is damaged or from a newer version; only its id and date are known.
  kind: 'login' | 'note' | 'generated' | 'unreadable';
  title: string;
  subtitle: string;
  has_password: boolean;
  updated_at: number;
};

// The backend stamps `created_at` on add.
export function blankItem(kind: Editable['type']): Editable {
  return kind === 'login'
    ? {
        type: 'login',
        title: '',
        urls: [],
        username: '',
        password: '',
        totp: null,
        notes: '',
        password_history: [],
        created_at: 0,
      }
    : { type: 'note', title: '', notes: '', created_at: 0 };
}
