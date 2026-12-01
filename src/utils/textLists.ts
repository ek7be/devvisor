/** The shared parse shape for free-text settings: split, normalise, filter. */
export function splitList<T>(
  text: string,
  separator: RegExp,
  normalize: (entry: string) => T,
  keep: (entry: T) => boolean,
): T[] {
  return text
    .split(separator)
    .map(normalize)
    .filter(keep);
}

export function parsePorts(text: string): number[] {
  return splitList(
    text,
    /[\n,]/,
    (entry) => Number(entry.trim()),
    (port) => Number.isInteger(port) && port > 0 && port <= 65535,
  );
}

export function parseRuntimes(text: string): string[] {
  return splitList(
    text,
    /[\n,]/,
    (entry) => entry.trim().toLowerCase(),
    Boolean,
  );
}

/** Paths are parsed only on save, so Enter and trailing spaces survive typing.
 *  `\r\n` also covers lines pasted from a Windows file. */
export function parseLines(text: string): string[] {
  return splitList(text, /\r?\n/, (line) => line.trim(), Boolean);
}
