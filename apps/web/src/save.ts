import type { Order, Placement } from './engine';

/** 只存部署、種子與命令；重新開啟時由引擎與同一個對手重打一遍，和正式重播的概念相同。 */
export interface Save {
  engine: number;
  map: string;
  /** 內建對手的名稱。 */
  enemy: string;
  force: Placement[];
  seed: number;
  turns: Order[][];
}

const KEY = 'code-wargame-save-2';

export function load(): Save | null {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? 'null') as Save | null;
  } catch {
    return null;
  }
}

export function store(save: Save | null) {
  try {
    if (save) localStorage.setItem(KEY, JSON.stringify(save));
    else localStorage.removeItem(KEY);
  } catch {
    // 無痕模式等情況存不了，不影響遊戲。
  }
}
