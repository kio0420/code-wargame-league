/** 由 `wargame league verify` 產生，欄位見 crates/league-cli/src/league/。名稱等文字來自玩家，不可信。 */
export interface Player {
  id: string;
  name: string;
  builtin: boolean;
  language: string;
  wasm: string;
}

export interface Row {
  player: number;
  rating: number;
  error: number;
  /** 明顯強於下一名。 */
  clear: boolean;
  won: number;
  drawn: number;
  lost: number;
}

export interface Game {
  number: number;
  sides: [number, number];
  map: string;
  seed: number;
  winner: 0 | 1 | null;
  headquarters: boolean;
  turns: number;
  replay: string;
  lost: [number, number];
  starved: [number, number];
  /** 步兵、裝甲、砲兵、偵察、工兵。 */
  kinds: [number[], number[]];
  comeback: number;
  forfeits: [string | null, string | null];
}

export interface Day {
  date: string;
  season_name: string;
  players: Player[];
  excluded: string[];
  void: number;
  rankings: { map: string; rows: Row[] }[];
  best: number | null;
  awards: { title: string; player: number; text: string; game: number | null }[];
  games: Game[];
}

export interface League {
  day: Day;
  /** 本季每天的名次，由舊到新。 */
  days: { date: string; rows: { id: string; rating: number; wasm: string }[] }[];
}

/** 單一檔案版由 scripts/single-file.mjs 內嵌。 */
interface Embedded {
  league: League;
  replays: Record<string, string>;
}
const embedded = globalThis as { __ENGINE__?: string; __LEAGUE__?: Embedded };
export const embeddedReplay = (id: string) => embedded.__LEAGUE__?.replays[id];

/** 還沒有比賽結果時回傳 `null`。 */
export async function loadLeague(): Promise<League | null> {
  if (embedded.__ENGINE__) return embedded.__LEAGUE__?.league ?? null;
  try {
    const get = async (name: string) => {
      const reply = await fetch(`league/${name}.json`);
      if (!reply.ok) throw new Error(name);
      return reply.json() as Promise<unknown>;
    };
    const { days } = (await get('index')) as Pick<League, 'days'>;
    const latest = days.at(-1);
    return latest ? { day: (await get(latest.date)) as Day, days } : null;
  } catch {
    return null;
  }
}
