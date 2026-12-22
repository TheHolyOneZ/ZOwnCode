export interface Piece {
  text: string;
  block: unknown;
}

export interface Hit {
  from: [piece: number, at: number];
  to: [piece: number, at: number];
}

const lower = (s: string) => {
  const all = s.toLowerCase();
  if (all.length === s.length) return all;
  return [...s].map((c) => (c.toLowerCase().length === c.length ? c.toLowerCase() : c)).join("");
};

export function findIn(pieces: Piece[], query: string, max = 2000): Hit[] {
  const want = lower(query);
  if (!want) return [];
  const starts: number[] = [];
  let all = "";
  pieces.forEach((p, i) => {
    if (i > 0 && p.block !== pieces[i - 1].block) all += "\n";
    starts.push(all.length);
    all += p.text;
  });
  const text = lower(all);
  const place = (at: number, end: boolean): [number, number] => {
    let lo = 0;
    let hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (end ? starts[mid] < at : starts[mid] <= at) lo = mid;
      else hi = mid - 1;
    }
    return [lo, Math.min(at - starts[lo], pieces[lo].text.length)];
  };
  const hits: Hit[] = [];
  let at = text.indexOf(want);
  while (at >= 0 && hits.length < max) {
    hits.push({ from: place(at, false), to: place(at + want.length, true) });
    at = text.indexOf(want, at + want.length);
  }
  return hits;
}
