import { useCallback, useMemo, useState } from 'react';
import crossing from '../../../maps/crossing.txt?raw';
import valley from '../../../maps/valley.txt?raw';
import { Board, neighbors, type Playback, type Scene } from './board';
import type { Cell, Command, Engine, Kind, Order, Placement, State, Unit } from './engine';
import { distance, key, same } from './hex';
import { Help } from './help';
import { load, store, type Save } from './save';
import { describe, KIND, type LogLine, place, SIDE, TERRAIN } from './text';

const MAPS = [
  { id: 'valley', name: '河谷', size: '16 × 12', text: valley },
  { id: 'crossing', name: '渡口', size: '32 × 24', text: crossing },
];
const mapText = (id: string) => (MAPS.find((m) => m.id === id) ?? MAPS[0]!).text;

type Mode = 'move' | 'attack' | 'bridge';

interface Match {
  save: Save;
  state: State;
  log: { turn: number; lines: LogLine[] }[];
}

/** 由存檔重算整場。引擎版本不同或資料損壞時放棄。 */
function restore(engine: Engine, version: number): Match | null {
  const save = load();
  if (!save || save.engine !== version || !MAPS.some((m) => m.id === save.map)) return null;
  try {
    let state = engine.start(mapText(save.map), save.force, save.seed);
    const log: Match['log'] = [];
    for (const orders of save.turns) {
      const r = engine.step(orders);
      state = r.state;
      log.unshift({ turn: state.turn, lines: lines(r.events) });
    }
    return { save, state, log };
  } catch {
    return null;
  }
}

const lines = (events: Parameters<typeof describe>[0][]) =>
  events.map(describe).filter((l): l is LogLine => l !== null);

export function App({ engine }: { engine: Engine }) {
  const rules = useMemo(() => engine.rules(), [engine]);
  const maxHp = useMemo(
    () => Object.fromEntries(rules.kinds.map((k) => [k.kind, k.hp])) as Record<Kind, number>,
    [rules],
  );
  const [match, setMatch] = useState<Match | null>(() => restore(engine, rules.engine));
  const [mapId, setMapId] = useState(match?.save.map ?? 'valley');
  const map = useMemo(() => engine.map(mapText(mapId)), [engine, mapId]);
  const [force, setForce] = useState<Placement[]>(match?.save.force ?? map.suggested);
  const [brush, setBrush] = useState<Kind | null>(null);

  const [selected, setSelected] = useState<number | null>(null);
  const [mode, setMode] = useState<Mode>('move');
  const [orders, setOrders] = useState<Map<number, Command>>(new Map());
  const [playback, setPlayback] = useState<(Playback & { next: Match }) | null>(null);
  const [showSupply, setShowSupply] = useState(false);
  const [help, setHelp] = useState(false);
  const [quitting, setQuitting] = useState(false);
  const [notice, setNotice] = useState('');

  const state = match?.state ?? null;
  const cost = (k: Kind) => rules.kinds.find((r) => r.kind === k)!.cost;
  const spent = force.reduce((sum, p) => sum + cost(p.kind), 0);
  const unit = state?.units.find((u) => u.id === selected) ?? null;
  const unitRules = unit ? rules.kinds.find((k) => k.kind === unit.kind)! : null;
  const active = Boolean(match && !state?.outcome && !playback);

  const terrainAt = useCallback(([c, r]: Cell) => map.terrain[r * map.width + c], [map]);
  const reach = useMemo(
    () => (active && unit && mode === 'move' ? engine.reach(unit.id) : []),
    [engine, active, unit, mode],
  );
  const bridgeable = useMemo(() => {
    if (!state || !unit || unit.kind !== 'engineer') return [];
    const built = new Set(state.works.filter((w) => w.bridge).map((w) => key(w.at)));
    return neighbors(unit.at).filter(
      (n) => n[0] >= 0 && n[0] < map.width && terrainAt(n) === 'river' && !built.has(key(n)),
    );
  }, [state, unit, map, terrainAt]);
  const targets = useMemo((): Cell[] => {
    if (!active || !state || !unit || !unitRules) return [];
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

  const pickSetup = (at: Cell) => {
    const here = force.findIndex((p) => same(p.at, at));
    if (here >= 0) {
      setSelected(selected === here ? null : here);
      setBrush(null);
      return;
    }
    if (!map.zone.some((z) => same(z, at))) return setNotice('只能部署在紅框內。');
    if (selected !== null) {
      setForce(force.map((p, i) => (i === selected ? { ...p, at } : p)));
      setSelected(null);
    } else if (brush) {
      if (spent + cost(brush) > rules.budget) return setNotice('預算不夠。');
      setForce([...force, { kind: brush, at }]);
    } else {
      return setNotice('先選兵種，再點紅框內的空格。');
    }
    setNotice('');
  };

  const pickPlay = (at: Cell) => {
    if (!active || !state) return;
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

  const begin = () => {
    try {
      const seed = crypto.getRandomValues(new Uint32Array(1))[0]!;
      const save: Save = { engine: rules.engine, map: mapId, force, seed, turns: [] };
      const next = { save, state: engine.start(mapText(mapId), force, seed), log: [] };
      store(save);
      setMatch(next);
      setOrders(new Map());
      setBrush(null);
      select(null);
    } catch (e) {
      setNotice((e as Error).message);
    }
  };

  const endTurn = () => {
    if (!match) return;
    const list: Order[] = [...orders].map(([id, command]) => ({ unit: id, ...command }));
    const r = engine.step(list);
    const save = { ...match.save, turns: [...match.save.turns, list] };
    store(save);
    const next = {
      save,
      state: r.state,
      log: [{ turn: r.state.turn, lines: lines(r.events) }, ...match.log],
    };
    select(null);
    setPlayback({ before: match.state, events: r.events, next });
  };
  const finishPlayback = useCallback(() => {
    if (!playback) return;
    setMatch(playback.next);
    setOrders(new Map());
    setPlayback(null);
  }, [playback]);

  const leave = () => {
    store(null);
    setMatch(null);
    setQuitting(false);
    setOrders(new Map());
    select(null);
  };
  const changeMap = (id: string) => {
    setMapId(id);
    setForce(engine.map(mapText(id)).suggested);
    select(null);
  };

  const waiting = state ? state.units.filter((u) => !orders.has(u.id)) : [];
  const scene: Scene = {
    map,
    state,
    force,
    orders,
    selected,
    reach,
    targets,
    showSupply,
    maxHp,
  };

  return (
    <div className="app">
      <header>
        <h1>兵推試玩</h1>
        {state ? (
          <div className="score">
            <span>第 {Math.min(state.turn + (state.outcome ? 0 : 1), rules.max_turns)} / {rules.max_turns} 回合</span>
            <span className="red">紅軍 {state.scores[0]}</span>
            <span className="blue">藍軍 {state.scores[1]}</span>
          </div>
        ) : (
          <span className="lead">你指揮紅軍，對手是電腦</span>
        )}
        <button type="button" onClick={() => setHelp(true)}>規則</button>
      </header>

      <Board
        scene={scene}
        playback={playback}
        onPlaybackEnd={finishPlayback}
        onPick={match ? pickPlay : pickSetup}
      />

      <aside>
        {!match && (
          <Setup
            {...{ rules, force, spent, brush, selected, mapId, changeMap }}
            onBrush={(k) => {
              setBrush(brush === k ? null : k);
              setSelected(null);
            }}
            onRemove={() => {
              setForce(force.filter((_, i) => i !== selected));
              setSelected(null);
            }}
            onClear={() => {
              setForce([]);
              setSelected(null);
            }}
            onSuggest={() => {
              setForce(map.suggested);
              setSelected(null);
            }}
          />
        )}

        {state?.outcome && <Result state={state} />}

        {match && state && !state.outcome && (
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

        {match && (
          <section>
            <h2>戰報</h2>
            {match.log.length === 0 && <p>結束第一回合後，這裡會列出發生的事。</p>}
            {match.log.slice(0, state?.outcome ? undefined : 12).map((t) => (
              <div className="turn" key={t.turn}>
                <h3>第 {t.turn} 回合</h3>
                {t.lines.length === 0 ? <p>沒有看到特別的事。</p> : (
                  <ul>{t.lines.map((l, i) => <li key={i} className={l.tone}>{l.text}</li>)}</ul>
                )}
              </div>
            ))}
            <p className="fine">種子 {match.save.seed}，狀態雜湊 {match.state.hash}</p>
          </section>
        )}
      </aside>

      <footer>
        <p role="status">{notice || (match && !state?.outcome ? waitingText(waiting.length) : '')}</p>
        {!match && (
          <button type="button" className="main" disabled={force.length === 0} onClick={begin}>開始對戰</button>
        )}
        {match && state?.outcome && (
          <button type="button" className="main" onClick={leave}>再玩一場</button>
        )}
        {match && !state?.outcome && (quitting ? (
          <>
            <button type="button" onClick={leave}>確定放棄</button>
            <button type="button" className="main" onClick={() => setQuitting(false)}>繼續打</button>
          </>
        ) : (
          <>
            <button type="button" onClick={() => setQuitting(true)}>放棄</button>
            <button type="button" aria-pressed={showSupply} onClick={() => setShowSupply(!showSupply)}>補給範圍</button>
            <button type="button" disabled={!active || waiting.length === 0} onClick={() => select(nextOf(waiting, selected))}>下一個</button>
            <button type="button" className="main" disabled={!active} onClick={endTurn}>結束回合</button>
          </>
        ))}
      </footer>
      {help && <Help rules={rules} onClose={() => setHelp(false)} />}
    </div>
  );
}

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

function cutText(u: Unit, rules: ReturnType<Engine['rules']>) {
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

function Result({ state }: { state: State }) {
  const { winner, by } = state.outcome!;
  const title = winner === null ? '平手' : winner === 'red' ? '你贏了' : '你輸了';
  const why =
    by === 'headquarters'
      ? `${SIDE[winner!]}守住了敵方總部。`
      : by === 'score'
        ? `時間到，${SIDE[winner!]}分數較高。`
        : '雙方分數差距不到 2%。';
  return (
    <section className={`result ${winner ?? 'draw'}`}>
      <h2>{title}</h2>
      <p>{why}紅軍 {state.scores[0]} 分，藍軍 {state.scores[1]} 分。迷霧已經揭開，可以看看對手剩下什麼。</p>
    </section>
  );
}

interface SetupProps {
  rules: ReturnType<Engine['rules']>;
  force: Placement[];
  spent: number;
  brush: Kind | null;
  selected: number | null;
  mapId: string;
  changeMap: (id: string) => void;
  onBrush: (k: Kind) => void;
  onRemove: () => void;
  onClear: () => void;
  onSuggest: () => void;
}

function Setup(p: SetupProps) {
  const left = p.rules.budget - p.spent;
  const chosen = p.selected === null ? undefined : p.force[p.selected];
  return (
    <>
      <section>
        <h2>地圖</h2>
        <div className="commands">
          {MAPS.map((m) => (
            <button type="button" key={m.id} aria-pressed={m.id === p.mapId} onClick={() => p.changeMap(m.id)}>
              {m.name} <small>{m.size}</small>
            </button>
          ))}
        </div>
      </section>
      <section>
        <h2>編組，剩餘預算 {left}</h2>
        <p>已經排好一組建議部隊，可以直接開始。想調整的話，選兵種後點紅框內的空格；點棋子再點空格可以換位置。</p>
        <ul className="kinds">
          {p.rules.kinds.map((k) => (
            <li key={k.kind}>
              <button type="button" aria-pressed={p.brush === k.kind} disabled={left < k.cost} onClick={() => p.onBrush(k.kind)}>
                <b>{KIND[k.kind].name}</b>
                <span>{k.cost}</span>
                <small>{KIND[k.kind].note}</small>
              </button>
            </li>
          ))}
        </ul>
        <div className="commands">
          <button type="button" disabled={!chosen} onClick={p.onRemove}>
            {chosen ? `移除${KIND[chosen.kind].name}` : '移除選取的'}
          </button>
          <button type="button" disabled={p.force.length === 0} onClick={p.onClear}>全部清空</button>
          <button type="button" onClick={p.onSuggest}>建議部隊</button>
        </div>
      </section>
    </>
  );
}
