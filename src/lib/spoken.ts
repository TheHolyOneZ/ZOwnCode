export function placeWords(
  text: string,
  head: string,
  words: string,
): { text: string; head: string } {
  const before = text.startsWith(head) ? head : text;
  const after = text.slice(before.length);
  const lead = before === "" || /[\s([{"'„“«/]$/.test(before) ? "" : " ";
  const trail = after !== "" && !/^[\s.,;:!?)\]}]/.test(after) ? " " : "";
  const next = before + lead + words + trail;
  return { text: next + after, head: next };
}
