import type { ItemKind } from "../../lib/api";
import { TONES, type Tone } from "../badge";
import { Icon } from "../icon";
import { KINDS } from "./kinds";

const COLOURS: Tone[] = ["blue", "green", "yellow", "purple", "cyan", "neutral"];

/** The same title always gets the same colour. Nothing is fetched from the item's website. */
function toneOf(title: string): Tone {
  let hash = 0;
  for (const character of title.toLowerCase()) {
    hash = (hash * 31 + character.codePointAt(0)!) >>> 0;
  }
  return COLOURS[hash % COLOURS.length]!;
}

type ItemTileProps = { kind: ItemKind; title: string; large?: boolean };

/** A login shows its first letter; the other kinds show their icon. */
export function ItemTile({ kind, title, large }: ItemTileProps) {
  const letter = /[\p{L}\p{N}]/u.exec(title)?.[0]?.toUpperCase();

  return (
    <span
      aria-hidden
      className={`grid shrink-0 place-items-center rounded-md font-semibold ${large ? "size-11 text-lg" : "size-7.5 text-sm"} ${TONES[toneOf(title)]}`}
    >
      {kind === "login" && letter ? (
        letter
      ) : (
        <Icon name={KINDS[kind].icon} size={large ? 20 : 15} />
      )}
    </span>
  );
}
