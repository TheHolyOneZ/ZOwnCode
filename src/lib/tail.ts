export interface Cut {
  first: number;
  skip: number;
}

export function cutAt(sizes: number[], from: number): Cut {
  let left = Math.max(0, from);
  for (let i = 0; i < sizes.length; i++) {
    if (left < sizes[i]) return { first: i, skip: left };
    left -= sizes[i];
  }
  return { first: Math.max(0, sizes.length - 1), skip: 0 };
}

export const startOf = (sizes: number[], index: number) =>
  sizes.slice(0, index).reduce((n, s) => n + s, 0);
