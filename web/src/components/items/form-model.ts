import type { FieldInput, FieldKind, ItemDetail, ItemKind, SaveItem } from "../../lib/api";
import { isSecretKind, TEMPLATES } from "./kinds";

export type DraftField = {
  id: string;
  label: string;
  kind: FieldKind;
  /** A secret the vault already holds. Its value is not loaded. */
  stored: boolean;
  /** Null keeps the stored value. */
  value: string | null;
  /** Added by the user or an import, not part of the kind's template. */
  custom: boolean;
  /** Already saved, so its kind is fixed. */
  existing: boolean;
};

export type Draft = {
  title: string;
  fields: DraftField[];
  tags: string[];
  /** The tag being typed. */
  tagText: string;
  favorite: boolean;
};

export const MAX_TAGS = 50;
export const MAX_FIELDS = 100;

const isUrlId = (id: string) => /^url(-\d+)?$/.test(id);

function blankField(id: string, label: string, kind: FieldKind, custom: boolean): DraftField {
  return { id, label, kind, stored: false, value: "", custom, existing: false };
}

/**
 * The form's starting state. A saved item keeps its fields in their order, and template fields it
 * does not have are added empty, at their place in the template.
 */
export function makeDraft(kind: ItemKind, item?: ItemDetail): Draft {
  const template = TEMPLATES[kind];
  const fields: DraftField[] = (item?.fields ?? []).map((field) => {
    const stored = isSecretKind(field.kind) && !field.empty;
    return {
      id: field.id,
      label: field.label,
      kind: field.kind,
      stored,
      value: stored ? null : (field.value ?? ""),
      custom: !template.some((entry) => entry.id === field.id) && !isUrlId(field.id),
      existing: true,
    };
  });

  template.forEach((entry, index) => {
    if (fields.some((field) => field.id === entry.id)) return;
    const later = template.slice(index + 1).map((next) => next.id);
    const at = fields.findIndex((field) => later.includes(field.id));
    const added = blankField(entry.id, entry.label, entry.kind, false);
    fields.splice(at === -1 ? fields.length : at, 0, added);
  });

  return {
    title: item?.title ?? "",
    fields,
    tags: [...(item?.tags ?? [])],
    tagText: "",
    favorite: item?.favorite ?? false,
  };
}

/** Adds another website after the last one. */
export function addUrl(draft: Draft): Draft {
  let number = 1;
  const taken = new Set(draft.fields.map((field) => field.id));
  while (taken.has(number === 1 ? "url" : `url-${number}`)) number += 1;

  const added = blankField(number === 1 ? "url" : `url-${number}`, "Website", "url", false);
  const last = draft.fields.findLastIndex((field) => isUrlId(field.id));
  const fields = [...draft.fields];
  fields.splice(last === -1 ? fields.length : last + 1, 0, added);

  return { ...draft, fields };
}

export function addCustom(draft: Draft): Draft {
  const id = `custom-${crypto.randomUUID()}`;
  return { ...draft, fields: [...draft.fields, blankField(id, "", "text", true)] };
}

/** Adds the typed tag, unless it is empty, known or one too many. */
export function commitTag(draft: Draft, text = draft.tagText): Draft {
  const tag = text.trim();
  const add = tag !== "" && !draft.tags.includes(tag) && draft.tags.length < MAX_TAGS;

  return { ...draft, tags: add ? [...draft.tags, tag] : draft.tags, tagText: "" };
}

/**
 * What to send. An empty template field is left out, which deletes it. A field with a stored
 * secret that was not changed sends null.
 */
export function toSave(draft: Draft, kind: ItemKind, id: string | null): SaveItem {
  const complete = commitTag(draft);
  const fields: FieldInput[] = complete.fields
    .filter((field) => field.custom || field.value === null || field.value !== "")
    .map(({ id, label, kind, value }) => ({ id, label: label.trim(), kind, value }));

  return {
    id,
    kind,
    title: complete.title.trim(),
    fields,
    tags: complete.tags,
    favorite: complete.favorite,
  };
}

/** The first thing to fix before saving, or null. */
export function draftProblem(draft: Draft): { field: string; message: string } | null {
  if (draft.title.trim() === "") return { field: "title", message: "Enter a title." };

  const unnamed = draft.fields.find((field) => field.custom && field.label.trim() === "");
  return unnamed ? { field: unnamed.id, message: "Name this field." } : null;
}
