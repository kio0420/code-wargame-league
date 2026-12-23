import type { Cell, GameEvent, Kind, Side, Terrain, UnitName } from './engine';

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
  OutOfRange: '超出射程',
  CannotFortify: '工事已到上限',
  CannotBridge: '這裡不能架橋',
};

export const place = ([c, r]: Cell) => `(${c},${r})`;
export const unitName = (u: UnitName) => `${SIDE[u.side]}${KIND[u.kind].name} ${u.id + 1}`;

export interface LogLine {
  text: string;
  tone: 'good' | 'bad' | 'plain';
}

export function describe(e: GameEvent): LogLine | null {
  const tone = (goodForRed: boolean) => (goodForRed ? 'good' : 'bad') as 'good' | 'bad';
  switch (e.type) {
    case 'invalid':
      return { text: `單位 ${e.unit + 1} 的命令無效：${REASON[e.reason] ?? e.reason}`, tone: 'bad' };
    case 'damaged':
      return {
        text: `${e.attacker ? unitName(e.attacker) : '看不見的敵軍'}攻擊${unitName(e.target)}，傷害 ${e.amount}`,
        tone: tone(e.target.side === 'blue'),
      };
    case 'missed':
      return { text: `${unitName(e.attacker)}攻擊 ${place(e.at)} 落空`, tone: tone(e.attacker.side === 'blue') };
    case 'destroyed':
      return { text: `${unitName(e.unit)}被殲滅`, tone: tone(e.unit.side === 'blue') };
    case 'blocked':
      return { text: `${unitName(e.unit)}想進入 ${place(e.at)}，被擋下`, tone: 'bad' };
    case 'captured':
      return { text: `${SIDE[e.by]}占領 ${place(e.at)} 的城市`, tone: tone(e.by === 'red') };
    case 'fortified':
      return { text: `${unitName(e.unit)}築好 ${e.level} 級工事`, tone: 'plain' };
    case 'bridge':
      return { text: `${unitName(e.unit)}在 ${place(e.at)} 架好橋`, tone: 'plain' };
    case 'supply_lost':
      return { text: `${unitName(e.unit)}失去補給`, tone: 'bad' };
    case 'supply_restored':
      return { text: `${unitName(e.unit)}恢復補給`, tone: 'good' };
    case 'starved':
      return { text: `${unitName(e.unit)}因斷補給損失 ${e.amount}`, tone: 'bad' };
    case 'moved':
      return null; // 動畫已經表達
  }
}
