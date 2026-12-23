import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Generated } from "../../lib/api";
import { errorMessage } from "../../lib/errors";
import { Checkbox } from "../checkbox";
import { Segmented } from "../segmented";
import { Bone } from "../skeleton";
import { StrengthMeter } from "../strength-meter";
import {
  CHARACTER_SETS,
  LENGTH,
  loadOptions,
  saveOptions,
  SEPARATORS,
  toRequest,
  WORDS,
  type GeneratorOptions,
} from "./options";
import { Slider } from "./slider";

/**
 * The choices and the value made from them. The value lives only in this state; the choices are
 * remembered.
 */
export function useGenerator() {
  const [options, setOptions] = useState(loadOptions);
  const [made, setMade] = useState<Generated | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Only the answer to the newest request counts.
  const latest = useRef(0);

  const regenerate = useCallback(async () => {
    const request = ++latest.current;
    try {
      const next = await api.call("generate", toRequest(options));
      if (request !== latest.current) return;
      setMade(next);
      setError(null);
    } catch (failure) {
      if (request !== latest.current) return;
      setMade(null);
      setError(errorMessage(failure));
    }
  }, [options]);

  useEffect(() => {
    saveOptions(options);
    void regenerate();
  }, [options, regenerate]);

  return { options, setOptions, made, error, regenerate };
}

export type Generator = ReturnType<typeof useGenerator>;

const colourOf = (character: string) => {
  if (/\p{L}/u.test(character)) return "text-ink";
  return /\d/.test(character) ? "text-link" : "text-purple";
};

/** Joins neighbours of one colour, so a long value is a few spans. */
function runs(value: string) {
  const parts: { text: string; colour: string }[] = [];
  for (const character of value) {
    const colour = colourOf(character);
    const last = parts.at(-1);
    if (last?.colour === colour) last.text += character;
    else parts.push({ text: character, colour });
  }
  return parts;
}

/** The value in a box of a fixed height, so its length moves nothing. */
export function GeneratedValue({
  generator,
  compact,
}: {
  generator: Generator;
  compact?: boolean;
}) {
  const { made, error } = generator;

  return (
    <div
      className={`flex overflow-y-auto rounded-lg border border-line bg-field px-4 ${compact ? "h-24 py-2" : "h-36 py-3"}`}
    >
      {error ? (
        <p role="alert" className="m-auto text-center text-sm text-red">
          {error}
        </p>
      ) : made ? (
        <output
          aria-label="Generated password"
          className={`m-auto max-w-full text-center font-mono break-all whitespace-pre-wrap select-text ${compact || made.value.length > 64 ? "text-base" : "text-xl"}`}
        >
          {runs(made.value).map((part, index) => (
            <span key={index} className={part.colour}>
              {part.text}
            </span>
          ))}
        </output>
      ) : (
        <Bone className="m-auto h-5 w-2/3" />
      )}
    </div>
  );
}

export function GeneratedStrength({ generator }: { generator: Generator }) {
  const strength = generator.made?.strength;

  return (
    <div>
      <StrengthMeter score={strength?.score ?? null} />
      <p className="h-4 truncate text-xs text-muted">
        {strength && `Time to guess: ${strength.crack_time}`}
      </p>
    </div>
  );
}

/** Characters or words, and what goes into them. */
export function GeneratorControls({ generator }: { generator: Generator }) {
  const { options, setOptions } = generator;
  const { mode, characters, words } = options;
  const change = (next: Partial<GeneratorOptions>) => setOptions({ ...options, ...next });
  const characterChange = (next: Partial<typeof characters>) =>
    change({ characters: { ...characters, ...next } });
  const wordChange = (next: Partial<typeof words>) => change({ words: { ...words, ...next } });
  const chosenSets = CHARACTER_SETS.filter(({ key }) => characters[key]).length;

  return (
    <div className="flex flex-col gap-4">
      <div>
        <Segmented
          label="Kind of password"
          value={mode}
          options={[
            { value: "characters", label: "Characters" },
            { value: "words", label: "Words" },
          ]}
          onChange={(next) => change({ mode: next })}
        />
      </div>

      {/* Both kinds take the same height, so switching moves nothing below. */}
      <div className="grid *:col-start-1 *:row-start-1">
        <div className={`flex flex-col gap-3 ${mode === "characters" ? "" : "invisible"}`}>
          <Amount
            label="Length"
            value={characters.length}
            range={LENGTH}
            onChange={(length) => characterChange({ length })}
          />
          <div className="flex flex-wrap gap-x-5 gap-y-2.5">
            {CHARACTER_SETS.map(({ key, label }) => (
              <Checkbox
                key={key}
                checked={characters[key]}
                // The last set cannot be turned off.
                disabled={characters[key] && chosenSets === 1}
                onChange={(checked) => characterChange({ [key]: checked })}
              >
                <span className="font-mono text-sm">{label}</span>
              </Checkbox>
            ))}
          </div>
          <div>
            <Checkbox
              checked={characters.avoid_ambiguous}
              onChange={(avoid_ambiguous) => characterChange({ avoid_ambiguous })}
            >
              Avoid look-alikes
            </Checkbox>
          </div>
        </div>

        <div className={`flex flex-col gap-3 ${mode === "words" ? "" : "invisible"}`}>
          <Amount
            label="Words"
            value={words.words}
            range={WORDS}
            onChange={(amount) => wordChange({ words: amount })}
          />
          <div className="flex flex-wrap items-center gap-3">
            <span className="w-16 text-sm font-medium text-soft">Separator</span>
            <Segmented
              label="Separator"
              value={words.separator}
              options={SEPARATORS}
              onChange={(separator) => wordChange({ separator })}
            />
          </div>
          <div className="flex flex-wrap gap-x-5 gap-y-2.5">
            <Checkbox
              checked={words.capitalize}
              onChange={(capitalize) => wordChange({ capitalize })}
            >
              Capitalize
            </Checkbox>
            <Checkbox checked={words.add_digit} onChange={(add_digit) => wordChange({ add_digit })}>
              Add a digit
            </Checkbox>
          </div>
        </div>
      </div>
    </div>
  );
}

type AmountProps = {
  label: string;
  value: number;
  range: { min: number; max: number };
  onChange: (value: number) => void;
};

function Amount({ label, value, range, onChange }: AmountProps) {
  return (
    <div className="flex items-center gap-3">
      <span className="w-16 shrink-0 text-sm font-medium text-soft">{label}</span>
      <Slider label={label} value={value} {...range} onChange={onChange} />
      <span className="w-8 shrink-0 text-right font-medium tabular-nums">{value}</span>
    </div>
  );
}
