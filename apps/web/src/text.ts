import type { Cell, Forfeit, GameEvent, Kind, Side, Terrain, UnitName } from './engine';

export const KIND: Record<Kind, { name: string; mark: string; note: string }> = {
  infantry: { name: '步兵', mark: '步', note: '在森林、山地與城市裡很難打' },
  armor: { name: '裝甲', mark: '甲', note: '平原最強，山地很慢' },
  artillery: { name: '砲兵', mark: '砲', note: '射程 3，移動前開火，怕被近身' },
  recon: { name: '偵察', mark: '偵', note: '看得遠、跑得快，戰力弱' },
  engineer: { name: '工兵', mark: '工', note: '能架橋，工事可築到 2 級' },
};

export const TERRAIN: Record<Terrain, string> = {
  plain: '平原',
  road: '道路',
  forest: '森林',
  mountain: '山地',
  city: '城市',
  river: '河流',
};

export const SIDE: Record<Side, string> = { red: '紅軍', blue: '藍軍' };

const REASON: Record<string, string> = {
  UnknownUnit: '單位已不存在',
  DuplicateOrder: '收到重複的命令',
  TooFar: '距離太遠',
  Impassable: '路徑不能通行',
  EmptyPath: '沒有指定路徑',
  OffMap: '目標在地圖外',
  NotAdjacent: '格子不相鄰',
  NotEngineer: '只有工兵能架橋',
  OutOfRange: '超出射程',
  CannotFortify: '工事已到上限',
  CannotBridge: '這裡不能架橋',
};

export const place = ([c, r]: Cell) => `(${c},${r})`;
export const unitName = (u: UnitName) => `${SIDE[u.side]} ${u.id + 1} 號${KIND[u.kind].name}`;

export interface LogLine {
  text: string;
  tone: 'good' | 'bad' | 'plain';
}

/** 指揮官失敗的原因，接在「紅軍的程式」後面。 */
export const FORFEIT: Record<Forfeit, string> = {
  out_of_fuel: '用完運算量，判負',
  crashed: '中途當掉，判負',
  stack_overflow: '遞迴太深，判負',
  too_much_memory: '要求太多記憶體，判負',
  bad_output: '送出格式錯誤的命令，判負',
  bad_deployment: '部署不合規則，判負',
};

/** `me` 是讀者的立場，決定好消息或壞消息；`null` 不分立場。 */
export function describe(e: GameEvent, me: Side | null): LogLine | null {
  const tone = (goodFor: Side): LogLine['tone'] => (me === null ? 'plain' : goodFor === me ? 'good' : 'bad');
  const other = (s: Side): Side => (s === 'red' ? 'blue' : 'red');
  const own = (good: boolean): LogLine['tone'] => (me === null ? 'plain' : good ? 'good' : 'bad');
  switch (e.type) {
    case 'invalid':
      return { text: `${e.unit ? unitName(e.unit) : '不存在的單位'}的命令無效：${REASON[e.reason] ?? e.reason}`, tone: own(false) };
    case 'damaged':
      return {
        text: `${e.attacker ? unitName(e.attacker) : '看不見的敵軍'}攻擊${unitName(e.target)}，傷害 ${e.amount}`,
        tone: tone(other(e.target.side)),
      };
    case 'missed':
      return { text: `${unitName(e.attacker)}攻擊 ${place(e.at)} 落空`, tone: tone(other(e.attacker.side)) };
    case 'destroyed':
      return { text: `${unitName(e.unit)}被殲滅`, tone: tone(other(e.unit.side)) };
    case 'blocked':
      return { text: `${unitName(e.unit)}想進入 ${place(e.at)}，被擋下`, tone: own(false) };
    case 'captured':
      return { text: `${SIDE[e.by]}占領 ${place(e.at)} 的城市`, tone: tone(e.by) };
    case 'fortified':
      return { text: `${unitName(e.unit)}築好 ${e.level} 級工事`, tone: 'plain' };
    case 'bridge':
      return { text: `${unitName(e.unit)}在 ${place(e.at)} 架好橋`, tone: 'plain' };
    case 'supply_lost':
      return { text: `${unitName(e.unit)}失去補給`, tone: own(false) };
    case 'supply_restored':
      return { text: `${unitName(e.unit)}恢復補給`, tone: own(true) };
    case 'starved':
      return { text: `${unitName(e.unit)}因斷補給損失 ${e.amount}`, tone: own(false) };
    case 'moved':
      return null; // 動畫已經表達
  }
}
