import { type ReactNode, useCallback, useMemo, useState } from 'react';
import { Board, neighbors, type Playback, type Scene } from './board';
import type { Cell, Command, Engine, GameEvent, Kind, MapInfo, Order, Rules, State, Unit } from './engine';
import { distance, key, same } from './hex';
import { describe, KIND, type LogLine, place, TERRAIN } from './text';

type Mode = 'move' | 'attack' | 'bridge';

export type Log = { turn: number; lines: LogLine[] }[];

export const logLines = (events: GameEvent[]) =>
  events.map((e) => describe(e, 'red')).filter((l): l is LogLine => l !== null);

export interface Resolved {
  events: GameEvent[];
  /** 動畫播完後才更新局面。 */
  commit: () => void;
}

interface Props {
  engine: Engine;
  rules: Rules;
  map: MapInfo;
  state: State;
  log: Log;
  maxTurns: number;
  title: string;
  links: ReactNode;
  finished: boolean;
  overview?: boolean;
  /** 側欄最上方與最下方。 */
  top?: ReactNode;
  bottom?: ReactNode;
  finishedFooter: ReactNode;
  quitLabel: string;
  onQuit: () => void;
  resolve: (orders: Order[]) => Promise<Resolved>;
}

/** 由真人指揮紅軍：選單位、下令、結束回合並播放結果。 */
export function Battle(p: Props) {
  const { engine, rules, map, state, log, finished, onQuit } = p;
  const [selected, setSelected] = useState<number | null>(null);
  const [mode, setMode] = useState<Mode>('move');
  const [orders, setOrders] = useState<Map<number, Command>>(new Map());
  const [playback, setPlayback] = useState<(Playback & Resolved) | null>(null);
  const [thinking, setThinking] = useState(false);
  const [showSupply, setShowSupply] = useState(false);
  const [quitting, setQuitting] = useState(false);
  const [notice, setNotice] = useState('');

  const maxHp = useMemo(() => hpTable(rules), [rules]);
  const unit = state.units.find((u) => u.id === selected) ?? null;
  const unitRules = unit ? rules.kinds.find((k) => k.kind === unit.kind)! : null;
  const active = !finished && !playback && !thinking;

  const terrainAt = useCallback(([c, r]: Cell) => map.terrain[r * map.width + c], [map]);
  const reach = useMemo(
    () => (active && unit && mode === 'move' ? engine.reach(unit.id) : []),
    [engine, active, unit, mode],
  );
  const bridgeable = useMemo(() => {
    if (!unit || unit.kind !== 'engineer') return [];
    const built = new Set(state.works.filter((w) => w.bridge).map((w) => key(w.at)));
    return neighbors(unit.at).filter(
      (n) => n[0] >= 0 && n[0] < map.width && terrainAt(n) === 'river' && !built.has(key(n)),
    );
  }, [state, unit, map, terrainAt]);
  const targets = useMemo((): Cell[] => {
    if (!active || !unit || !unitRules) return [];
    if (mode === 'bridge') return bridgeable;
    const inRange = (at: Cell) => distance(at, unit.at) >= 1 && distance(at, unit.at) <= unitRules.range;
    if (mode === 'move') return state.enemies.map((e) => e.at).filter(inRange);
    return map.terrain
      .map((_, i): Cell => [i % map.width, Math.floor(i / map.width)])
      .filter(inRange);
  }, [active, state, unit, unitRules, mode, bridgeable, map]);

  const select = (id: number | null) => {
    setSelected(id);
    setMode('move');
    setNotice('');
  };
  const give = (command: Command | null) => {
    if (!unit) return;
    const next = new Map(orders);
    if (command) next.set(unit.id, command);
    else next.delete(unit.id);
    setOrders(next);
    setMode('move');
    setNotice('');
  };

  const pickPlay = (at: Cell) => {
    if (!active) return;
    if (unit && mode !== 'move') {
      if (!targets.some((t) => same(t, at))) {
        setNotice(mode === 'attack' ? '超出射程。' : '只能在相鄰、沒有橋的河流格架橋。');
        return;
      }
      give(mode === 'attack' ? { type: 'attack', at } : { type: 'build_bridge', at });
      return;
    }
    const own = state.units.find((u) => same(u.at, at));
    if (own && own.id === selected) return select(null);
    if (unit && targets.some((t) => same(t, at))) return give({ type: 'attack', at });
    const to = unit && reach.find((r) => same(r.at, at));
    // 友軍所在的格子優先當作選取；要跟進友軍的位置，請再點一次。
    if (own && !(to && orders.get(own.id)?.type === 'move')) return select(own.id);
    if (to) {
      give({ type: 'move', path: to.path });
      if (to.crowded) setNotice('這條路要穿過友軍。友軍沒有同時離開的話，會被擋下。');
      return;
    }
    if (own) return select(own.id);
    const enemy = state.enemies.find((e) => same(e.at, at));
    if (enemy) {
      setNotice(`藍軍${KIND[enemy.kind].name}，生命 ${enemy.hp} / ${maxHp[enemy.kind]}。${unit ? '現在打不到。' : ''}`);
    } else if (unit) {
      setNotice('這回合走不到那裡。');
    } else {
      setNotice(`${place(at)} ${TERRAIN[terrainAt(at)!]}`);
    }
  };

  const endTurn = async () => {
    const list: Order[] = [...orders].map(([id, command]) => ({ unit: id, ...command }));
    select(null);
    setThinking(true);
    try {
      const r = await p.resolve(list);
      setPlayback({ before: state, ...r });
    } catch (e) {
      setNotice((e as Error).message);
    }
    setThinking(false);
  };
  const finishPlayback = useCallback(() => {
    if (!playback) return;
    playback.commit();
    setOrders(new Map());
    setPlayback(null);
  }, [playback]);

  const waiting = state.units.filter((u) => !orders.has(u.id));
  const scene: Scene = {
    map,
    state,
    force: [],
    orders,
    selected,
    reach,
    targets,
    overlays: showSupply && !playback ? [{ side: 'red', cells: state.supply[0] }] : [],
    maxHp,
  };

  return (
    <div className="app">
      <header>
        <h1>{p.title}</h1>
        <div className="score">
          <span>第 {Math.min(state.turn + (finished ? 0 : 1), p.maxTurns)} / {p.maxTurns} 回合</span>
          <span className="red">紅軍 {state.scores[0]}</span>
          <span className="blue">藍軍 {state.scores[1]}</span>
        </div>
        <div className="links">{p.links}</div>
      </header>

      <Board
        scene={scene}
        playback={playback}
        onPlaybackEnd={finishPlayback}
        onPick={pickPlay}
        overview={p.overview}
      />

      <aside>
        {p.top}
        {!finished && (
          <>
            {unit && unitRules ? (
              <section className="unit">
                <h2>{KIND[unit.kind].name} {unit.id + 1}</h2>
                <p>
                  生命 {unit.hp} / {unitRules.hp}，攻擊 {unitRules.attack}，防禦 {unitRules.defense}
                  <br />
                  位置 {place(unit.at)} {TERRAIN[terrainAt(unit.at)!]}
                  {terrainAt(unit.at) !== 'river' && `，防禦 ${unitRules.guard[terrainAt(unit.at)!]}%`}
                </p>
                {unit.cut > 0 && <p className="warn">{cutText(unit, rules)}</p>}
                {unit.blocked && <p className="warn">上回合的移動被擋下。</p>}
                <p className="order">{orderText(orders.get(unit.id), engine, unit)}</p>
                <div className="commands">
                  <button type="button" aria-pressed={mode === 'move'} onClick={() => setMode('move')}>移動</button>
                  <button type="button" aria-pressed={mode === 'attack'} onClick={() => setMode('attack')}>攻擊格子</button>
                  <button type="button" disabled={!canFortify(unit, state, unitRules.max_fort, terrainAt(unit.at))} onClick={() => give({ type: 'fortify' })}>築工事</button>
                  {unit.kind === 'engineer' && (
                    <button type="button" disabled={bridgeable.length === 0} aria-pressed={mode === 'bridge'} onClick={() => setMode('bridge')}>架橋</button>
                  )}
                  <button type="button" onClick={() => give({ type: 'hold' })}>待命</button>
                  <button type="button" disabled={!orders.has(unit.id)} onClick={() => give(null)}>取消命令</button>
                </div>
                <p className="hint">{HINT[mode]}</p>
              </section>
            ) : (
              <section className="unit">
                <h2>下令</h2>
                <p>點地圖上的紅軍棋子，或從下面的清單選。雙方同時行動，所以要猜對手會去哪裡。</p>
              </section>
            )}
            <section>
              <h2>部隊</h2>
              <ul className="roster">
                {state.units.map((u) => (
                  <li key={u.id}>
                    <button type="button" disabled={!active} aria-pressed={u.id === selected} onClick={() => select(u.id)}>
                      <b>{KIND[u.kind].name} {u.id + 1}</b>
                      <span>{u.hp}{u.cut > 0 && ' 斷'}</span>
                      <small>{SHORT[orders.get(u.id)?.type ?? 'none']}</small>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          </>
        )}
        <section>
          <h2>戰報</h2>
          {log.length === 0 && <p>結束第一回合後，這裡會列出發生的事。</p>}
          {log.slice(0, finished ? undefined : 12).map((t) => (
            <div className="turn" key={t.turn}>
              <h3>第 {t.turn} 回合</h3>
              {t.lines.length === 0 ? <p>沒有看到特別的事。</p> : (
                <ul>{t.lines.map((l, i) => <li key={i} className={l.tone}>{l.text}</li>)}</ul>
              )}
            </div>
          ))}
          {p.bottom}
        </section>
      </aside>

      <footer>
        <p role="status">{notice || (thinking ? '對手正在思考…' : finished ? '' : waitingText(waiting.length))}</p>
        {finished ? p.finishedFooter : quitting ? (
          <>
            <button type="button" onClick={onQuit}>確定{p.quitLabel}</button>
            <button type="button" className="main" onClick={() => setQuitting(false)}>繼續打</button>
          </>
        ) : (
          <>
            <button type="button" onClick={() => setQuitting(true)}>{p.quitLabel}</button>
            <button type="button" aria-pressed={showSupply} onClick={() => setShowSupply(!showSupply)}>補給範圍</button>
            <button type="button" disabled={!active || waiting.length === 0} onClick={() => select(nextOf(waiting, selected))}>下一個</button>
            <button type="button" className="main" disabled={!active} onClick={() => void endTurn()}>結束回合</button>
          </>
        )}
      </footer>
    </div>
  );
}

export const hpTable = (rules: Rules) =>
  Object.fromEntries(rules.kinds.map((k) => [k.kind, k.hp])) as Record<Kind, number>;

const HINT: Record<Mode, string> = {
  move: '亮起的格子可以移動，虛線的要穿過友軍才到得了。紅框是打得到的敵軍。點友軍打算離開的格子可以跟進。',
  attack: '點紅框內的格子。近戰在移動後結算，可以預先打敵軍會走進來的空格。',
  bridge: '點紅框內的河流。橋下一回合就能走，雙方都能用。',
};
const SHORT = {
  none: '未下令',
  hold: '待命',
  move: '移動',
  attack: '攻擊',
  fortify: '築工事',
  build_bridge: '架橋',
};

const waitingText = (n: number) => (n ? `還有 ${n} 個單位沒下令，會待在原地。` : '全部下令完成。');

function nextOf(waiting: Unit[], selected: number | null) {
  return (waiting.find((u) => u.id > (selected ?? -1)) ?? waiting[0])?.id ?? null;
}

function canFortify(u: Unit, state: State, limit: number, terrain: string | undefined) {
  const level = state.works.find((w) => same(w.at, u.at))?.fort ?? 0;
  return terrain !== 'river' && level < limit;
}

function cutText(u: Unit, rules: Rules) {
  const effects = [
    u.cut >= rules.weakened_after && `攻擊降為 ${rules.weakened_attack}%`,
    u.cut >= rules.starve_after && `每回合損失 ${rules.starve_percent}% 生命`,
  ].filter(Boolean);
  return `斷補給 ${u.cut} 回合${effects.length ? `：${effects.join('，')}` : '，暫時還沒有影響'}。`;
}

function orderText(order: Command | undefined, engine: Engine, u: Unit) {
  switch (order?.type) {
    case undefined:
      return '還沒有命令。';
    case 'hold':
      return '待命。';
    case 'fortify':
      return '在原地築工事。';
    case 'move':
      return `移動到 ${place(order.path[order.path.length - 1]!)}。`;
    case 'build_bridge':
      return `在 ${place(order.at)} 架橋。`;
    case 'attack': {
      const f = engine.forecast(u.id, order.at);
      return f
        ? `攻擊 ${place(order.at)}，預估傷害 ${f.min} 到 ${f.max}（目標剩 ${f.hp}）。`
        : `攻擊 ${place(order.at)}，那裡目前沒有看到敵軍。`;
    }
  }
}
