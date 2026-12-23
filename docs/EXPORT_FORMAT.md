# Export format

An export is two files with the same content and the same passphrase (at least 10 characters):

- `secret-sparrow-YYYYMMDD-HHMMSS.kdbx` opens in KeePassXC and other KeePass programs.
- `secret-sparrow-YYYYMMDD-HHMMSS.json.age` decrypts with the `age` or `rage` tool.

The time in the name is UTC. Both files are decrypted again and compared with the vault's items before they are written, and existing files are never overwritten.

Anyone who has a file and guesses the passphrase reads everything in it, so choose a long one.

## JSON

The file is in the [age format](https://age-encryption.org/v1) with a passphrase (scrypt, work factor 18). Decrypting it needs about 256 MiB of memory.

```sh
age --decrypt secret-sparrow-20261223-140509.json.age
```

This prints every secret. Write it to a file only on a disk you trust, and delete the file afterwards.

The result is one UTF-8 JSON object. All times are milliseconds since 1970 in UTC.

| Key           | Type   | Meaning                                |
| ------------- | ------ | -------------------------------------- |
| `format`      | string | Always `secret-sparrow-export`.        |
| `version`     | number | Version of this schema, now `1`.       |
| `exported_at` | number | When the export was made.              |
| `items`       | array  | Personal items, as `{ "id", "item" }`. |
| `env`         | array  | Env values.                            |

`id` is 32 lowercase hex characters. `item` has:

| Key          | Type             | Meaning                                |
| ------------ | ---------------- | -------------------------------------- |
| `kind`       | string           | `login`, `note`, `card` or `identity`. |
| `title`      | string           | The name of the item.                  |
| `fields`     | array            | Its values, in display order.          |
| `tags`       | array of strings | Labels.                                |
| `favorite`   | boolean          | Whether it is a favorite.              |
| `history`    | array            | Earlier passwords, newest first.       |
| `created_at` | number           | When it was added.                     |
| `updated_at` | number           | When it last changed.                  |

A field is `{ "id", "label", "kind", "value" }`. `kind` is one of `text`, `url`, `email`, `phone`, `date`, `password`, `number`, `totp` and `note`. A `totp` value is an `otpauth://` address or a base32 secret. An entry of `history` is `{ "field", "value", "replaced_at" }`, where `field` is the id of the field it belonged to.

An env value is `{ "project", "stage", "name", "value", "note", "created_at", "rotated_at", "updated_at" }`.

Projects, approval rules and settings are not exported.

## KDBX

The file is KDBX 4 with AES-256 and Argon2id (256 MiB, 3 passes, 4 lanes).

- Personal items are in the group `Personal`. Env values are in `Env / <project> / <stage>`, with the key name as title and the value as password.
- The fields `username`, `password`, `url`, `notes` and `totp` become `UserName`, `Password`, `URL`, `Notes` and `otp`. A base32 one-time secret is written as an `otpauth://` address with 6 digits and 30 seconds.
- Other fields become custom attributes named after their label. A repeated name gets a number, such as `Password (2)`.
- Secret values are stored as protected attributes. So is any text that XML could change, such as text with outer spaces.
- A favorite item has the tag `Favorite`. A semicolon or comma in a tag becomes `_`, and the attribute `Tags (exact)` keeps the original tags, one per line.
- Earlier passwords are in the entry's history.

KDBX has no place for the item kind, the field ids or the date an env value was rotated, and it keeps times to the second. Use the JSON file when you need those.
