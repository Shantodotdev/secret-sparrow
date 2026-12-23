import type { FieldKind, ItemKind } from "../../lib/api";
import type { IconName } from "../icon";

export const KINDS: Record<ItemKind, { label: string; icon: IconName }> = {
  login: { label: "Login", icon: "key-round" },
  note: { label: "Secure note", icon: "note" },
  card: { label: "Card", icon: "card" },
  identity: { label: "Identity", icon: "identity" },
};

export const KIND_LIST = Object.keys(KINDS) as ItemKind[];

export const isKind = (value: unknown): value is ItemKind =>
  typeof value === "string" && Object.hasOwn(KINDS, value);

export type FieldTemplate = { id: string; label: string; kind: FieldKind; hint?: string };

const notes: FieldTemplate = { id: "notes", label: "Notes", kind: "note" };

/** The fixed fields of each kind, in the order the form shows them. */
export const TEMPLATES: Record<ItemKind, FieldTemplate[]> = {
  login: [
    { id: "username", label: "Username", kind: "text" },
    { id: "password", label: "Password", kind: "password" },
    { id: "totp", label: "One-time code", kind: "totp", hint: "Secret or otpauth:// address" },
    { id: "url", label: "Website", kind: "url", hint: "https://" },
    notes,
  ],
  note: [{ id: "notes", label: "Note", kind: "note" }],
  card: [
    { id: "holder", label: "Name on card", kind: "text" },
    { id: "number", label: "Card number", kind: "number" },
    { id: "expiry", label: "Expires", kind: "date", hint: "YYYY-MM" },
    { id: "code", label: "Security code", kind: "number" },
    { id: "pin", label: "PIN", kind: "number" },
    notes,
  ],
  identity: [
    { id: "name", label: "Full name", kind: "text" },
    { id: "email", label: "Email", kind: "email" },
    { id: "phone", label: "Phone", kind: "phone" },
    { id: "address", label: "Address", kind: "text" },
    { id: "birthday", label: "Birthday", kind: "date", hint: "YYYY-MM-DD" },
    { id: "company", label: "Company", kind: "text" },
    notes,
  ],
};

/** Matches `FieldKind::is_secret` in the core: these values are never loaded into the page. */
export const isSecretKind = (kind: FieldKind) =>
  kind === "password" || kind === "number" || kind === "totp" || kind === "note";

/** A field name inside a sentence such as "Copy password". Keeps names like PIN. */
export const inSentence = (label: string) =>
  /^\p{Lu}\p{Ll}/u.test(label) ? label[0]!.toLowerCase() + label.slice(1) : label;
