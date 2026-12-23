# Components

Screens are built from these. Colors, sizes and radii come from the tokens in `../styles.css`
only. See every state at `/gallery` (`bun --filter @secret-sparrow/web dev:mock`).

## Frame

| Component         | Props                                                                                            |
| ----------------- | ------------------------------------------------------------------------------------------------ |
| `Page`            | `width="full" \| "readable"`, `fill` (no page scroll; panels scroll)                             |
| `PageHeader`      | `title`, `actions?`, `badge?`                                                                    |
| `Panel`           | `title?`, `action?`, `flush?` (no padding, for rows)                                             |
| `StatCard`        | `label`, `value` (undefined shows a placeholder), `tone?="yellow"\|"red"`, `to?`                 |
| `SplitView`       | `list`, `detail`, `open`, `onClose`, `label` (drawer title below 1100px)                         |
| `Tabs`            | `label`, `tabs: {label, to, params?, count?, exact?}[]`                                          |
| `ListRow`         | `label`, `title`, `leading?`, `detail?`, `meta?`, `actions?`, `selected?`, `link?` or `onClick?` |
| `ListGroupHeader` | `label`, `count?`, `icon?`, `collapsed`, `onToggle`                                              |

Put rows in a container with `onKeyDown={moveBetweenRows}` (`lib/focus`). Long lists: use
`@tanstack/react-virtual` with 45px (`h-row`) rows.

## Controls

| Component                | Props                                                                                                                                                                       |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Button`                 | `variant="primary"\|"secondary"\|"ghost"\|"danger"`, `size="sm"\|"md"`, `icon?`, `busy?`; `iconOnly` needs `icon` and `label`. `buttonClass(variant, size)` styles a `Link` |
| `Field`                  | `label`, `error?`, `hideLabel?`, `aside?`; labels the control inside                                                                                                        |
| `Input`                  | input props, `icon?`, `trailing?`, `mono?`                                                                                                                                  |
| `PasswordInput`          | input props; show/hide, never autofilled                                                                                                                                    |
| `Textarea`               | textarea props, `mono?`                                                                                                                                                     |
| `Checkbox`               | `checked`, `onChange(boolean)`, `children?` or `aria-label`, `disabled?`                                                                                                    |
| `Switch`                 | `checked`, `onChange(boolean)`, `label`, `disabled?`                                                                                                                        |
| `Segmented`              | `label`, `value`, `options: {value, label, icon?}[]`, `onChange`                                                                                                            |
| `Select`, `FilterSelect` | `label`, `value`, `options: {value, label, icon?, iconClassName?}[]`, `onChange`, `placeholder?`, `disabled?`                                                               |
| `SearchInput`            | `value`, `onChange`, `label`, `placeholder?`, `onKeyDown?`; `/` focuses, Esc clears                                                                                         |
| `Menu`                   | `label`, `items: ({label, onSelect, icon?, shortcut?, danger?, disabled?} \| "separator")[]`, `trigger?: {icon?, text?, variant?, size?}`, `placement?`                     |
| `ContextMenu`            | `label`, `items`, `children`                                                                                                                                                |
| `Tooltip`                | `text`, `placement?`, `children`                                                                                                                                            |

## Overlays

| Component       | Props                                                                                                                    |
| --------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `Modal`         | `open`, `onClose`, `title`, `footer?`, `size="sm"\|"md"\|"lg"`, `hideHeader?`                                            |
| `Drawer`        | as `Modal`, `size="md"\|"lg"`                                                                                            |
| `ConfirmDialog` | `open`, `onClose`, `title`, `confirmLabel`, `onConfirm` (may return a promise), `danger?`, `typeToConfirm?`, `children?` |

Mark the control to focus first with `data-autofocus`. Keep `Modal` mounted and switch `open`,
so it can animate out and give focus back. Forms inside reset with `key={String(open)}`.

## Values and feedback

| Component                                                                  | Props                                                                 |
| -------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| `Masked`                                                                   | `length?` (only when the count is meant to show)                      |
| `RevealValue`                                                              | `label`, `reveal: () => Promise<string>`, `multiline?`                |
| `CopyButton`                                                               | `label`, `copy: () => Promise<Copied>`, `size?`                       |
| `Fingerprint`                                                              | `value: string \| null`                                               |
| `RelativeTime`                                                             | `at` (ms)                                                             |
| `StrengthMeter`                                                            | `score: 0..4 \| null`                                                 |
| `Progress`                                                                 | `value`, `max`, `label`                                               |
| `Badge`                                                                    | `tone?="neutral"\|"blue"\|"green"\|"yellow"\|"red"\|"purple"\|"cyan"` |
| `Kbd`, `Icon`, `Logo`, `Spinner`                                           | `Icon`: `name` (see `icon.tsx`), `size?`                              |
| `EmptyState`                                                               | `icon`, `title`, `action?`                                            |
| `ErrorState`                                                               | `error`, `onRetry?`                                                   |
| `Bone`, `SkeletonRows`, `SkeletonCards`, `SkeletonPanel`, `SkeletonFields` | `rows` / `count` / `fields`                                           |
| `toast.error(message)`, `toast.copied(clearsAt)`                           | `lib/toast`                                                           |

`PersonalGate` (`error?`, `children`) shows the unlock in place of personal items.

## Data

- Reads: `useQuery(overviewQuery)` and the rest of `lib/queries`. Personal reads live under the
  `PERSONAL` key, which is dropped when personal items lock.
- Changes and secrets: `const save = useCommand("save_item", { onDone, onError })`, then
  `await save.run(args)`; it answers undefined after a reported failure. `save.busy` goes to the
  button.
- Never put a secret in a query or a mutation cache. For reveal and copy, pass
  `() => api.call(...)` to `RevealValue` and `CopyButton`.
- `useStatus()` gives the agent's status. `lib/format` has `relativeTime`, `dateTime`, `count`.

## Shortcuts and routes

`useShortcut({ keys: "mod+n", label: "New login", group: "This screen", run })` works while the
component is mounted and shows up in the `?` list. Plain keys are off while typing and while a
dialog is open.

Every route names its sidebar entry: `staticData: { section: "items" }`.
