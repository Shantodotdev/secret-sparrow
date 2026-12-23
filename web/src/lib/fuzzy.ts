/**
 * How well `query` matches `text`, or null when some character of the query is missing. Higher
 * is better: a whole prefix beats a word start, which beats letters scattered through the text.
 */
export function fuzzyScore(query: string, text: string): number | null {
  const wanted = query.trim().toLowerCase();
  const target = text.toLowerCase();
  if (wanted === "") return 0;

  const found = target.indexOf(wanted);
  if (found === 0) return 1000 - target.length;
  if (found > 0) {
    return (isWordStart(target, found) ? 800 : 600) - found - target.length / 100;
  }

  let score = 0;
  let from = 0;
  let previous = -2;
  for (const character of wanted.replaceAll(" ", "")) {
    const at = target.indexOf(character, from);
    if (at === -1) return null;

    if (at === previous + 1) score += 12;
    else if (isWordStart(target, at)) score += 9;
    else score += 1;

    previous = at;
    from = at + 1;
  }

  return score - target.length / 100;
}

function isWordStart(text: string, at: number): boolean {
  return at === 0 || /[\s\-_./:]/.test(text[at - 1] ?? "");
}

/** The entries that match, best first. Equal scores keep the given order. */
export function fuzzyRank<Entry>(
  query: string,
  entries: readonly Entry[],
  textOf: (entry: Entry) => string,
): Entry[] {
  return entries
    .map((entry) => ({ entry, score: fuzzyScore(query, textOf(entry)) }))
    .filter((match): match is { entry: Entry; score: number } => match.score !== null)
    .sort((a, b) => b.score - a.score)
    .map((match) => match.entry);
}
