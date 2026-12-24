import { type ReactNode, useEffect, useMemo, useState } from 'react';
import { Board, type Playback, type Scene } from './board';
import { hpTable } from './battle';
import type { Engine, Kind, ReplayInfo } from './engine';
import type { Day, Game, League, Row } from './league-data';
import { mapName } from './maps';
import { openFile } from './replay';
import { fetchReplay } from './samples';
import { FORFEIT, KIND } from './text';

type Go = (route: string) => void;
interface Props {
  league: League;
  go: Go;
}

const REPO = 'https://github.com/kio0420/code-wargame-league';
const KINDS: Kind[] = ['infantry', 'armor', 'artillery', 'recon', 'engineer'];

const percent = (part: number, whole: number) => (whole ? `${Math.round((part * 100) / whole)}%` : '–');
/** 平手算半場。 */
const rate = (r: Pick<Row, 'won' | 'drawn' | 'lost'>) => percent(r.won + r.drawn / 2, r.won + r.drawn + r.lost);
const record = (r: Pick<Row, 'won' | 'drawn' | 'lost'>) => `${r.won} 勝 ${r.drawn} 平 ${r.lost} 負`;

function Page({ title, go, children }: { title: string; go: Go; children: ReactNode }) {
  return (
    <main className="menu wide">
      <div className="top">
        <h1>{title}</h1>
        <nav className="commands" aria-label="主選單">
          <button type="button" onClick={() => go('#')}>聯賽</button>
          <button type="button" onClick={() => go('#rank')}>排行榜</button>
          <button type="button" onClick={() => go('#arena')}>練兵場</button>
          <button type="button" onClick={() => go('#learn')}>教學</button>
          <button type="button" onClick={() => go('#replay')}>看重播</button>
        </nav>
      </div>
      {children}
    </main>
  );
}

function Name({ day, player, go }: { day: Day; player: number; go: Go }) {
  const p = day.players[player]!;
  return (
    <button type="button" className="link name" onClick={() => go(`#bot-${p.id}`)}>
      {p.name}{p.builtin && <small>（內建）</small>}
    </button>
  );
}

const versus = (day: Day, g: Game) => `${day.players[g.sides[0]]!.name} 對 ${day.players[g.sides[1]]!.name}`;

export function Home({ engine, league, go }: Props & { engine: Engine }) {
  const { day } = league;
  const best = day.games.find((g) => g.number === day.best);
  return (
    <Page title="程式兵推聯賽" go={go}>
      <p>玩家寫「指揮官程式」，系統每天讓所有程式互相對戰。{day.season_name}，{day.date} 共 {day.games.length} 場。</p>
      {best && (
        <section>
          <h2>今日最佳戰役：{versus(day, best)}</h2>
          <Showcase engine={engine} id={best.replay} />
          <p>{mapName(best.map)}，{best.turns} 回合。今天領先換手最多次的一場。</p>
          <div className="commands">
            <button type="button" className="main" onClick={() => go(`#replay-${best.replay}`)}>看完整重播</button>
          </div>
        </section>
      )}
      <section>
        <h2>排名前五</h2>
        <Ranking day={day} rows={day.rankings[0]!.rows.slice(0, 5)} go={go} />
        <div className="commands"><button type="button" onClick={() => go('#rank')}>完整排行榜</button></div>
      </section>
      {day.awards.length > 0 && (
        <section>
          <h2>趣味獎項</h2>
          <ul className="awards">
            {day.awards.map((a) => {
              const game = day.games.find((g) => g.number === a.game);
              return (
                <li key={a.title}>
                  <b>{a.title}</b> <Name day={day} player={a.player} go={go} />
                  <p>{a.text}</p>
                  {game && <button type="button" onClick={() => go(`#replay-${game.replay}`)}>看這場</button>}
                </li>
              );
            })}
          </ul>
        </section>
      )}
      <section>
        <h2>開始參賽</h2>
        <p>先上五堂課學會規則，再用 Rust 或 AssemblyScript 寫出你的指揮官，最後用 Pull Request 提交。</p>
        <div className="commands">
          <button type="button" onClick={() => go('#learn')}>上五堂課</button>
          <a className="button" href={`${REPO}/blob/main/CONTRIBUTING.md`} target="_blank" rel="noreferrer">參賽規則</a>
        </div>
      </section>
    </Page>
  );
}

/** 自動播放一場。偏好減少動態效果的人只看到開局。 */
function Showcase({ engine: shared, id }: { engine: Engine; id: string }) {
  const [engine] = useState(() => shared.fork());
  const [info, setInfo] = useState<ReplayInfo | null>(null);
  const [turn, setTurn] = useState(0);
  const [playback, setPlayback] = useState<Playback | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let here = true;
    fetchReplay(id)
      .then((file) => here && setInfo(openFile(engine, file)))
      .catch(() => here && setFailed(true));
    return () => {
      here = false;
    };
  }, [engine, id]);

  const state = useMemo(() => info && engine.frame(turn, 'all').state, [engine, info, turn]);
  useEffect(() => {
    if (!info || !state || playback || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const last = info.turns.length - 1;
    // 播完停一下再從頭開始。
    const timer = setTimeout(() => {
      if (turn >= last) setTurn(0);
      else setPlayback({ before: state, events: engine.frame(turn + 1, 'all').events, speed: 2 });
    }, turn >= last ? 4000 : 300);
    return () => clearTimeout(timer);
  }, [engine, info, state, playback, turn]);

  const maxHp = useMemo(() => hpTable(engine.rules()), [engine]);
  const scene = useMemo((): Scene | null => info && state && {
    map: info.info, state, force: [], orders: new Map(), selected: null, reach: [], targets: [], overlays: [], maxHp,
  }, [info, state, maxHp]);
  if (failed) return <p className="warn">無法載入這場重播。</p>;
  return (
    <div className="showcase">
      {scene && (
        <Board scene={scene} playback={playback} overview onPick={() => {}} onPlaybackEnd={() => {
          setPlayback(null);
          setTurn(turn + 1);
        }} />
      )}
      {scene && <span>第 {turn} 回合</span>}
    </div>
  );
}

function Ranking({ day, rows, go }: { day: Day; rows: Row[]; go: Go }) {
  return (
    <div className="scroll">
      <table className="ranking">
        <thead>
          <tr><th>名次</th><th>指揮官</th><th>實力</th><th>得分率</th><th>戰績</th><th>和下一名相比</th></tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={r.player}>
              <td>{i + 1}</td>
              <td><Name day={day} player={r.player} go={go} /></td>
              <td>{r.rating} <small>± {r.error}</small></td>
              <td>{rate(r)}</td>
              <td>{record(r)}</td>
              <td>{r.clear ? '明顯較強' : '還分不出高下'}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const ALL = 'all';

export function RankPage({ league, go }: Props) {
  const { day } = league;
  const [map, setMap] = useState(ALL);
  const rows = day.rankings.find((r) => r.map === map)?.rows ?? [];
  const games = useMemo(() => day.games.filter((g) => map === ALL || g.map === map), [day, map]);
  const decided = games.filter((g) => g.winner !== null);
  const red = decided.filter((g) => g.winner === 0).length;
  const units = KINDS.map((_, k) => games.reduce((sum, g) => sum + g.kinds[0][k]! + g.kinds[1][k]!, 0));
  const total = units.reduce((a, b) => a + b, 0);
  return (
    <Page title="排行榜" go={go}>
      <p>{day.season_name}，{day.date}</p>
      <div className="commands" role="group" aria-label="地圖">
        {day.rankings.map((r) => (
          <button type="button" key={r.map} aria-pressed={r.map === map} onClick={() => setMap(r.map)}>
            {r.map === ALL ? '全部地圖' : mapName(r.map)}
          </button>
        ))}
      </div>
      <section>
        <Ranking day={day} rows={rows} go={go} />
        <p className="hint">實力由當天全部場次以 Bradley–Terry 模型估算，平均是 1500，差 400 分時強者約有 91% 的勝率。± 是 95% 的範圍。得分率把平手算半場。</p>
        {day.excluded.length > 0 && <p className="hint">沒有通過檢查或執行時間過長而未出賽：{day.excluded.join('、')}</p>}
        {day.void > 0 && <p className="hint">有 {day.void} 場因機器問題作廢，不列入計算。</p>}
      </section>
      <section>
        <h2>對戰矩陣</h2>
        <p className="hint">每一格是左邊的指揮官對上方對手的得分率。</p>
        <Matrix day={day} games={games} rows={rows} />
      </section>
      <section>
        <h2>平衡</h2>
        <p>
          分出勝負的場次裡紅方占 {percent(red, decided.length)}，平手 {percent(games.length - decided.length, games.length)}。
          部署的單位：{KINDS.map((k, i) => `${KIND[k].name} ${percent(units[i]!, total)}`).join('、')}。
        </p>
      </section>
    </Page>
  );
}

function Matrix({ day, games, rows }: { day: Day; games: Game[]; rows: Row[] }) {
  /** `兩人的位置` 對應前者的得分與場數。 */
  const table = useMemo(() => {
    const table = new Map<string, [number, number]>();
    for (const g of games) {
      for (const side of [0, 1] as const) {
        const key = `${g.sides[side]}-${g.sides[1 - side]}`;
        const [points, count] = table.get(key) ?? [0, 0];
        table.set(key, [points + (g.winner === null ? 0.5 : g.winner === side ? 1 : 0), count + 1]);
      }
    }
    return table;
  }, [games]);
  const name = (r: Row) => day.players[r.player]!.name;
  return (
    <div className="scroll">
      <table>
        <thead><tr><th>指揮官</th>{rows.map((r) => <th key={r.player} scope="col">{name(r)}</th>)}</tr></thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.player}>
              <th scope="row">{name(r)}</th>
              {rows.map((c) => {
                const cell = table.get(`${r.player}-${c.player}`);
                return <td key={c.player}>{cell ? percent(...cell) : '–'}</td>;
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const LANGUAGE: Record<string, string> = { rust: 'Rust', assemblyscript: 'AssemblyScript' };

export function BotPage({ league, id, go }: Props & { id: string }) {
  const { day, days } = league;
  const me = day.players.findIndex((p) => p.id === id);
  const player = day.players[me];
  if (!player) {
    return <Page title="找不到這支指揮官" go={go}><p>它可能沒有參加最近一次比賽。</p></Page>;
  }
  const rows = day.rankings[0]!.rows;
  const rank = (p: number) => rows.findIndex((r) => r.player === p);
  const row = rows[rank(me)]!;
  /** 我的場次，`side` 是我的陣營。 */
  const mine = day.games.filter((g) => g.sides.includes(me)).map((g) => ({ ...g, side: g.sides.indexOf(me) as 0 | 1 }));
  const other = (g: (typeof mine)[number]) => g.sides[1 - g.side]!;
  const sum = (f: (g: (typeof mine)[number]) => number) => mine.reduce((total, g) => total + f(g), 0);
  const units = KINDS.map((_, k) => sum((g) => g.kinds[g.side][k]!));
  const total = units.reduce((a, b) => a + b, 0);
  const won = mine.filter((g) => g.winner === g.side);
  const lost = mine.filter((g) => g.winner !== null && g.winner !== g.side);
  // 贏過最強的對手，與輸給最弱的對手。
  const proud = won.sort((a, b) => rank(other(a)) - rank(other(b)) || b.comeback - a.comeback)[0];
  const sorry = lost.sort((a, b) => rank(other(b)) - rank(other(a)))[0];
  const history = days
    .map((d) => ({ date: d.date, place: d.rows.findIndex((r) => r.id === id) + 1, row: d.rows.find((r) => r.id === id) }))
    .flatMap((d) => (d.row ? [{ ...d, row: d.row }] : []));
  return (
    <Page title={player.name} go={go}>
      <p>
        第 {rank(me) + 1} 名，實力 {row.rating} ± {row.error}，{record(row)}。
        {player.builtin
          ? '平台的內建對手，所有人都能在本機和它對戰。'
          : <>作者 <a href={`https://github.com/${encodeURIComponent(id)}`} target="_blank" rel="noreferrer">{id}</a>，使用 {LANGUAGE[player.language] ?? player.language}。原始碼未驗證是否和程式一致。</>}
      </p>
      <section>
        <h2>風格</h2>
        <ul className="facts">
          <li>編組：{KINDS.map((k, i) => ({ k, n: units[i]! })).filter((u) => u.n > 0).sort((a, b) => b.n - a.n).map((u) => `${KIND[u.k].name} ${percent(u.n, total)}`).join('、') || '沒有部署'}</li>
          <li>獲勝方式：占領總部 {won.filter((g) => g.headquarters).length} 場，其他 {won.filter((g) => !g.headquarters).length} 場</li>
          <li>平均 {Math.round(sum((g) => g.turns) / Math.max(1, mine.length))} 回合結束，每場損失 {(sum((g) => g.lost[g.side]) / Math.max(1, mine.length)).toFixed(1)} 個單位，擊敗 {(sum((g) => g.lost[g.side === 0 ? 1 : 0]) / Math.max(1, mine.length)).toFixed(1)} 個</li>
          {sum((g) => g.starved[g.side]) > 0 && <li>共 {sum((g) => g.starved[g.side])} 個單位因斷補給消失</li>}
          {mine.some((g) => g.forfeits[g.side]) && <li className="warn">有 {mine.filter((g) => g.forfeits[g.side]).length} 場因程式失敗判負</li>}
        </ul>
      </section>
      {(proud || sorry) && (
        <section>
          <h2>代表戰役</h2>
          <ul className="kinds">
            {proud && <li><button type="button" onClick={() => go(`#replay-${proud.replay}`)}><b>贏過第 {rank(other(proud)) + 1} 名 {day.players[other(proud)]!.name}</b><small>{mapName(proud.map)}，{proud.turns} 回合</small></button></li>}
            {sorry && <li><button type="button" onClick={() => go(`#replay-${sorry.replay}`)}><b>輸給第 {rank(other(sorry)) + 1} 名 {day.players[other(sorry)]!.name}</b><small>{mapName(sorry.map)}，{sorry.turns} 回合</small></button></li>}
          </ul>
        </section>
      )}
      <section>
        <h2>每場重播</h2>
        {rows.filter((r) => r.player !== me && mine.some((g) => other(g) === r.player)).map((r) => (
          <details key={r.player}>
            <summary>對{day.players[r.player]!.name} <small>{summary(mine.filter((g) => other(g) === r.player))}</small></summary>
            <ul className="kinds">
              {mine.filter((g) => other(g) === r.player).map((g) => {
                const forfeit = g.forfeits.find((f) => f !== null);
                return (
                  <li key={g.number}>
                    <button type="button" onClick={() => go(`#replay-${g.replay}`)}>
                      <b>{g.winner === null ? '平手' : g.winner === g.side ? '獲勝' : '落敗'}</b>
                      <small>{mapName(g.map)}，擔任{g.side ? '藍軍' : '紅軍'}，{g.turns} 回合，種子 {g.seed}{forfeit && `，${FORFEIT[forfeit as keyof typeof FORFEIT] ?? ''}`}</small>
                    </button>
                  </li>
                );
              })}
            </ul>
          </details>
        ))}
      </section>
      <section>
        <h2>名次與版本</h2>
        <div className="scroll">
          <table>
            <thead><tr><th>日期</th><th>名次</th><th>實力</th><th>版本</th></tr></thead>
            <tbody>
              {history.map((h, i) => (
                <tr key={h.date}>
                  <td>{h.date}</td><td>{h.place}</td><td>{h.row.rating}</td>
                  <td>{i === 0 || history[i - 1]!.row.wasm !== h.row.wasm ? `新版本 ${h.row.wasm.slice(0, 8)}` : '相同'}</td>
                </tr>
              )).reverse()}
            </tbody>
          </table>
        </div>
      </section>
    </Page>
  );
}

const summary = (games: { winner: 0 | 1 | null; side: 0 | 1 }[]) => {
  const won = games.filter((g) => g.winner === g.side).length;
  const drawn = games.filter((g) => g.winner === null).length;
  return record({ won, drawn, lost: games.length - won - drawn });
};
