import type { CharacterSpec, Generate, WordSpec } from "../../lib/api";

export type GeneratorOptions = {
  mode: "characters" | "words";
  characters: CharacterSpec;
  words: WordSpec;
};

export const LENGTH = { min: 8, max: 128 };
export const WORDS = { min: 3, max: 12 };

export const SEPARATORS = [
  { value: "-", label: "-" },
  { value: ".", label: "." },
  { value: "_", label: "_" },
  { value: " ", label: "Space" },
  { value: "", label: "None" },
];

export const CHARACTER_SETS = [
  { key: "lowercase", label: "a-z" },
  { key: "uppercase", label: "A-Z" },
  { key: "digits", label: "0-9" },
  { key: "symbols", label: "!@#" },
] as const;

export const DEFAULT_OPTIONS: GeneratorOptions = {
  mode: "characters",
  characters: {
    length: 20,
    lowercase: true,
    uppercase: true,
    digits: true,
    symbols: true,
    avoid_ambiguous: true,
  },
  words: { words: 5, separator: "-", capitalize: true, add_digit: true },
};

const KEY = "ssp.generator";

const record = (value: unknown): Record<string, unknown> =>
  typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};

const flag = (value: unknown, fallback: boolean) => (typeof value === "boolean" ? value : fallback);

const bounded = (value: unknown, { min, max }: typeof LENGTH, fallback: number) =>
  typeof value === "number" && Number.isInteger(value)
    ? Math.min(max, Math.max(min, value))
    : fallback;

/** Reads stored choices. Anything missing or out of range falls back to the default. */
export function parseOptions(text: string | null): GeneratorOptions {
  let stored: unknown;
  try {
    stored = JSON.parse(text ?? "null");
  } catch {
    stored = null;
  }

  const all = record(stored);
  const chosen = record(all.characters);
  const words = record(all.words);
  const fallback = DEFAULT_OPTIONS;

  const characters: CharacterSpec = {
    length: bounded(chosen.length, LENGTH, fallback.characters.length),
    lowercase: flag(chosen.lowercase, true),
    uppercase: flag(chosen.uppercase, true),
    digits: flag(chosen.digits, true),
    symbols: flag(chosen.symbols, true),
    avoid_ambiguous: flag(chosen.avoid_ambiguous, true),
  };
  if (!CHARACTER_SETS.some(({ key }) => characters[key])) characters.lowercase = true;

  return {
    mode: all.mode === "words" ? "words" : "characters",
    characters,
    words: {
      words: bounded(words.words, WORDS, fallback.words.words),
      separator: SEPARATORS.some(({ value }) => value === words.separator)
        ? (words.separator as string)
        : fallback.words.separator,
      capitalize: flag(words.capitalize, true),
      add_digit: flag(words.add_digit, true),
    },
  };
}

/** The choices only. A generated value is never stored. */
export function loadOptions(): GeneratorOptions {
  return parseOptions(localStorage.getItem(KEY));
}

export function saveOptions(options: GeneratorOptions) {
  localStorage.setItem(KEY, JSON.stringify(options));
}

export const toRequest = (options: GeneratorOptions): Generate =>
  options.mode === "words" ? { words: options.words } : { characters: options.characters };
