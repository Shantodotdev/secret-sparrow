import { expect, test } from "bun:test";
import type { ItemDetail } from "../../lib/api";
import { addUrl, commitTag, makeDraft, toSave } from "./form-model";

const saved: ItemDetail = {
  id: "1",
  kind: "login",
  title: "Demo",
  fields: [
    { id: "username", label: "Username", kind: "text", value: "demo", empty: false },
    { id: "password", label: "Password", kind: "password", value: null, empty: false },
    { id: "notes", label: "Notes", kind: "note", value: null, empty: true },
    { id: "extra", label: "Recovery", kind: "password", value: null, empty: false },
  ],
  tags: [],
  favorite: false,
  history: [],
  created_at: 0,
  updated_at: 0,
};

test("a saved secret that was not touched is kept, never blanked", () => {
  const sent = toSave(makeDraft("login", saved), "login", "1");

  expect(sent.fields.map(({ id, value }) => [id, value])).toEqual([
    ["username", "demo"],
    ["password", null],
    ["extra", null],
  ]);
});

test("template fields go to their place and websites get new ids", () => {
  const draft = addUrl(makeDraft("login", saved));

  expect(draft.fields.map((field) => field.id)).toEqual([
    "username",
    "password",
    "totp",
    "url",
    "url-2",
    "notes",
    "extra",
  ]);
});

test("a tag still being typed is saved, once", () => {
  const draft = { ...commitTag(makeDraft("note"), "work"), tagText: " work " };

  expect(toSave(draft, "note", null).tags).toEqual(["work"]);
});
