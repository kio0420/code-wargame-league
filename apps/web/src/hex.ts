import type { Cell } from './engine';

export const key = ([c, r]: Cell) => `${c},${r}`;
export const same = (a: Cell, b: Cell) => a[0] === b[0] && a[1] === b[1];

/** 尖角朝上的六角格，外接圓半徑為 1 時的中心座標；奇數列右移半格。 */
export const center = ([c, r]: Cell): [number, number] => [
  Math.sqrt(3) * (c + (r & 1) / 2 + 0.5),
  1.5 * r + 1,
];

export const distance = (a: Cell, b: Cell) => {
  const q = (h: Cell) => h[0] - (h[1] >> 1);
  const [dq, dr] = [q(a) - q(b), a[1] - b[1]];
  return (Math.abs(dq) + Math.abs(dr) + Math.abs(dq + dr)) / 2;
};

export const nearestCell = (x: number, y: number, width: number, height: number): Cell | null => {
  let best: Cell | null = null;
  let gap = 1;
  const row = Math.round((y - 1) / 1.5);
  for (let r = Math.max(0, row - 1); r <= Math.min(height - 1, row + 1); r++) {
    const col = Math.round(x / Math.sqrt(3) - 0.5 - (r & 1) / 2);
    if (col < 0 || col >= width) continue;
    const [cx, cy] = center([col, r]);
    const d = Math.hypot(cx - x, cy - y);
    if (d < gap) [best, gap] = [[col, r], d];
  }
  return best;
};
