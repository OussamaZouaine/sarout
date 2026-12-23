# Sarout fill spec

How the extension puts a login into a page. Which logins a page may get is decided by the app ([ORIGIN.md](ORIGIN.md)); this covers what happens in the browser.

## Steps

Filling starts with the user's click. The one script on every page (`page.content.ts`) only watches what the user submits (below).

1. **Open the popup.** The background script lists the logins of the tab's page. It also runs `find-login.js` in every frame, and lists the logins of each frame of another origin that has a login form. The popup groups them by site. A page that can't be filled itself (`http`) can still hold a frame that can. At most five other origins are asked about.
2. **Click a login.** The popup sends the item's ID and the origin it was listed under. The background script runs `fill-login.js` in the frames of that origin that had a form (always including the page itself, if the login is the page's), one at a time, and stops at the first it could fill.
3. **A frame with fields asks for the login.** Its message carries no address and no item: the background script takes the frame's origin from the browser (`sender.origin`) and answers only the frame it is trying, and only if that is still the origin the user clicked. It then calls `get_login` with that origin, and the app matches the item again.
4. **The answer goes to the document that asked**, as the reply to its message, so a frame that navigates meanwhile gets nothing.

`sender.origin`, not `sender.url`: a sandboxed frame keeps its URL but has the origin `null`, and must get nothing.

A click is good for one fill, for at most 4 seconds. The form is never submitted.

## Fields

Only an `<input>` that is enabled, editable and visible counts, including those in shadow roots, open or closed. `autocomplete` decides first; where a page doesn't say, whole words of the field's name and ID, then of its placeholder and labels, then of the form's attributes do (patterns in `fields.ts`). Fields are classified before any is found to be covered.

- **Kind of password field:** current, new or neither (a one-time code, card code or PIN). Password fields in one form with no text field between them belong together: two are a new password and its confirmation, three are the current one then the new one twice, and one before a declared new one is current. A lone one in a signup form is new.
- **Password:** the first current one, `autocomplete="current-password"` before the rest. New ones are never filled from a saved login.
- **Username:** one with `autocomplete="username"` in the password's form, else the last email or account-named field before the password in that form, else the last text field before it. Fields outside any form count as one form.
- **No password field on the page** (first step of a multi-step login): a field with `autocomplete="username"`, one named as a user name or identifier, or an email field in a sign-in form. The user clicks again on the password step.

## Visible

A field must pass all of these before the login is requested; one that fails is passed over for the next. It must still be displayed when it is filled:

- displayed, not `visibility: hidden`, not under an `opacity: 0` ancestor, and at least 8 × 8 pixels
- on screen after scrolling to it, which also fails for a frame that is off-screen or has no size
- on top at its centre, or under its own `<label>`: another element there means the user can't see or click it

**Not detected:** a field made nearly transparent or hidden with a CSS `filter`, one covered by an element that lets clicks through (`pointer-events: none`), and a frame that its parent page made transparent or covered. In all of them the password still goes only to the site the user picked by name in the popup.

## Inline menu

A click on a login or new-password field, or ArrowDown in it, opens `menu.html` under it (above, if there is no room). Never on focus alone, so a page can't open it with `autofocus`.

- **Login field:** the logins of the frame's origin. No logins, no menu; a locked vault says so.
- **Empty new-password field:** a password from `generate`, the same one for that tab and origin for ten minutes unless the user asks for another. **Use password** fills every new-password field of the form.
- The menu is an iframe in a closed shadow root, so the page reads none of it. The field's page talks to the background script over a port, which belongs to that document: after a navigation, nothing arrives. The origin is the port's `sender.origin`.
- A pick fills only if the menu was still on top and not transparent when it was made, and the field passes the checks under "Visible" before the login is asked for. Scrolling, resizing, Escape, Tab, Enter, a click elsewhere or the field going away closes it. In a modal dialog the menu sits inside the dialog.
- A generated password is dropped from the extension after its ten minutes.

**Not detected:** an overlay that lets clicks through, or a menu the page shrinks or clips, can draw a click onto a login. It fills the page's own form with a login of its own origin. In a small frame the menu is cut off at the frame's edge.

## Saving

Enter in a field, or a click on a button that submits or says so (log in, sign up, continue, save and the like), reads that form's displayed fields. Only events the browser marks as the user's count, and `submit` is not one of them: a page's script can fire a trusted one with `requestSubmit`, and could test guesses against a saved password by watching for the prompt. A field seen as a password still counts after a "show password" button turns it into text.

- The new password of a signup or change form is taken, else the current one. Two new ones that differ are ignored.
- The first step of a multi-step login only remembers the username, for the password that follows on the same origin.
- The background script takes the origin from `sender.origin` and asks the app (`check_login`). Nothing is shown for a login already saved.
- The submitted login waits in `storage.session` (memory only, closed to pages and content scripts) for two minutes, until the user answers the prompt or closes the tab. With the vault locked, the prompt asks for an unlock and checks again.
- The prompt is `prompt.html` in an iframe inside a closed shadow root, at the top right of the tab. It never receives the password.

**Not detected:** a page can't read or script the prompt, but it can cover it or make it transparent and draw a click onto **Save** or **Update**. That saves what the page submitted, for its own site; an updated password keeps the old one in history. A login that the site then refuses is offered all the same.

## Permissions

`https://*/*`: the content script runs on every https page, and a login form may be in a frame from another site, which `activeTab` doesn't cover. `storage` is for `storage.session`, `alarms` for dropping an unanswered login after its two minutes.
