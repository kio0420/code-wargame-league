import { embeddedReplay } from './league-data';

/** 內建對手的示範戰役。檔案由 crates/league-cli/tests/replay.rs 核對，見該處說明。 */
const files = import.meta.glob<string>('../samples/*.cwr', { query: '?inline', import: 'default', eager: true });

export const SAMPLES = [
  {
    id: '55b209707cb7404279e27d89017d3d77',
    title: '斷糧對參謀',
    note: '渡口，16 回合。紅軍想切斷補給，藍軍直取總部。',
  },
  {
    id: 'ac142e9353c3eb3563f4ab11d9ac07f4',
    title: '烏龜對斷糧',
    note: '河谷，120 回合。防守對奪城，靠分數分出勝負。',
  },
  {
    id: 'f19e3d00987e612893d1000edc9c94e7',
    title: '參謀對烏龜',
    note: '渡口，120 回合。進攻方占下多數城市，但攻不破總部。',
  },
];

/** 取得重播檔：示範戰役已經包在網頁裡，其他的從網站下載。 */
export async function fetchReplay(id: string): Promise<Uint8Array> {
  if (!/^[0-9a-f]{32}$/.test(id)) throw new Error('網址裡的重播編號不正確。');
  const embedded = files[`../samples/${id}.cwr`];
  if (embedded) return Uint8Array.from(atob(embedded.split(',')[1]!), (c) => c.charCodeAt(0));
  const league = embeddedReplay(id);
  if (league) return Uint8Array.from(atob(league), (c) => c.charCodeAt(0));
  const reply = await fetch(`replays/${id}.cwr`).catch(() => null);
  if (!reply?.ok) throw new Error('找不到這場重播，網站只保留最近 7 天，更早的在 GitHub 的 Releases。');
  return new Uint8Array(await reply.arrayBuffer());
}
