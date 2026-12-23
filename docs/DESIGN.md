# Desktop app design

The app is a sibling of [Super Sparrow](https://github.com/Shantodotdev/super-sparrow): neat, clean, modern and easy to use, with a lot of features that stay out of the way. The reference screens show the target look. Their text is invented.

- [Home](design/reference-home.png): stat cards, panels, sidebar.
- [List](design/reference-list.png): filters, grouped rows, list and board switch, primary button.
- [Split view](design/reference-split-view.png): tree, tabs, toolbar and detail side by side.

Match the feel, spacing and quality. Write the components for this project, and give the app its own logo.

## Look

- Dark, near-black surfaces: page `#08090b`, sidebar `#07080a`, panels one step lighter with a thin `#20242b` border and 12 to 16px corners.
- Text `#edf0f6`, secondary `#aab6c8`, muted `#7f8ea3`. Inter, 14px base, headings 34px and 18px.
- One blue for primary actions and focus. Color otherwise carries meaning: small colored icons in the sidebar, status and severity. No gradients or glow for decoration.
- Pill-shaped search and buttons, compact 34px sidebar rows, 45px list rows, uppercase 12px section labels.
- Short, quick transitions (120 to 240ms), off when the system asks for reduced motion.
- Define the colors, radii and sizes once as theme tokens. A light theme can come later.

## Screens

- **Sidebar:** Vault (Home, All items, Favorites, Generator, Security report), Projects (each env project with its stages), System (Approvals with a count, Activity, Settings), and the lock button.
- **First run:** create a vault, master password with strength, save the recovery kit, optional import.
- **Locked:** master password, PIN or security key. Shows nothing about the contents.
- **Home:** counts, waiting approvals, recent activity, weak or reused passwords, last backup.
- **Personal items:** list with search, filters and tags beside a detail pane; edit in place or in a drawer; one-time codes with a countdown; password history.
- **Env project:** keys by stage with masked values, fingerprints and dates; a comparison across stages; missing keys; import.
- **Approvals:** waiting requests, saved rules with revoke.
- **Settings:** unlock and auto-lock, backup and restore, import and export, agents and the hook, appearance, about. Each is its own route.
- **Command palette** (Ctrl+K), a shortcut list, and a tray menu with lock state.

## Behavior

- Nothing moves when state changes. Buttons keep their width while busy, and columns keep theirs.
- Show a skeleton in the shape of the content, never a "Loading" text.
- A successful action shows its result in place, with no success message. Copying is the exception, because it has no visible result. Errors are toasts in plain words.
- Every page and tab is its own route. Never use the browser's own dialogs or a native select.
- One focus ring, never two. Nothing is reachable only by mouse. Focus returns to where it was when a modal closes, and modals never stack.
- Copy is short: no description under a title, no helper text that repeats a label.
- Values are masked by default, in a fixed-width form that does not show the length unless it is given as a number.

## Sizes

Check every screen at 1024×700 (smallest window), 1280×720, 1366×768, 1440×900, 1920×1080 and 2560×1440, at 100% and 150% display scale, with empty, normal and very long content.

- Below 1100px the sidebar becomes an icon rail. In a split view the detail pane opens as a drawer.
- On wide screens lists use the room, while forms and text keep a readable width.
- No horizontal page scroll. Panels scroll on their own, and toolbars stay in view.
