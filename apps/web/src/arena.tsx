import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Battle, hpTable, type Log, logLines } from './battle';
import { Board, type Scene } from './board';
import { addLocal, Bot, botName, BUILTIN, isLocal, MAX_WASM_BYTES } from './bots';
import type { Cell, Engine, Kind, Order, Placement, Rules, State } from './engine';
import { Help } from './help';
import { same } from './hex';
import { MAPS, mapText } from './maps';
import { openLocal } from './replay';
import { load, store, type Save } from './save';
import { KIND, SIDE } from './text';

interface Match {
  save: Save;
  state: State;
  log: Log;
  enemy: Bot;
}

/** 開始一場真人對指揮官的對戰，並重打存檔裡已經下過的命令。 */
async function start(engine: Engine, save: Save): Promise<Match> {
  const map = mapText(save.map);
  const enemy = await Bot.load(save.enemy, '藍軍');
  try {
    const force = await enemy.init(engine.initInput(map, save.seed, 'blue'));
    let state = engine.start(map, save.force, save.seed, force);
    const log: Log = [];
    for (const orders of save.turns) {
      const r = engine.step(orders, await enemy.turn(engine.turnInput('blue')));
      state = r.state;
      log.unshift({ turn: state.turn, lines: logLines(r.events) });
    }
    return { save, state, log, enemy };
  } catch (e) {
    enemy.close();
    throw e;
  }
}

/** 讓兩支指揮官打完一場，回傳重播檔。 */
async function duel(
  engine: Engine,
  map: string,
  seed: number,
  ids: [string, string],
  onTurn: (turn: number) => void,
  stop: AbortSignal,
): Promise<Uint8Array> {
  const bots: Bot[] = [];
  const close = () => bots.forEach((b) => b.close());
  stop.addEventListener('abort', close);
  try {
    for (const [i, id] of ids.entries()) {
      bots.push(await Bot.load(id, i ? '藍軍' : '紅軍'));
      stop.throwIfAborted();
    }
    const [red, blue] = bots as [Bot, Bot];
    let state = engine.start(
      map,
      await red.init(engine.initInput(map, seed, 'red')),
      seed,
      await blue.init(engine.initInput(map, seed, 'blue')),
    );
    while (!state.outcome) {
      onTurn(state.turn + 1);
      try {
        const orders = [red.turn(engine.turnInput('red')), blue.turn(engine.turnInput('blue'))] as const;
        state = engine.step(...(await Promise.all(orders))).state;
      } catch (e) {
        throw new Error(`第 ${state.turn + 1} 回合，${(e as Error).message}`);
      }
      stop.throwIfAborted();
    }
    return engine.saveReplay();
  } finally {
    stop.removeEventListener('abort', close);
    close();
  }
}

export function Arena({ engine: shared, league, go }: { engine: Engine; league: boolean; go: (route: string) => void }) {
  // 教學與練兵場各用一份引擎，才不會互相覆蓋進行中的對戰。
  const [engine] = useState(() => shared.fork());
  const rules = useMemo(() => engine.rules(), [engine]);
  const [match, setMatch] = useState<Match | null>(null);
  const [saved] = useState(() => {
    const save = load();
    return save?.engine === rules.engine && MAPS.some((m) => m.id === save.map) ? save : null;
  });
  const [busy, setBusy] = useState(saved ? '正在接續上次的對戰…' : '');
  const [help, setHelp] = useState(false);
  const [notice, setNotice] = useState('');
  const enemy = useRef<Bot | null>(null);

  const map = useMemo(() => (match ? engine.map(mapText(match.save.map)) : null), [engine, match?.save.map]);

  const open = useCallback((m: Match | null) => {
    enemy.current?.close();
    enemy.current = m?.enemy ?? null;
    setMatch(m);
  }, []);

  useEffect(() => {
    let here = true;
    if (saved) {
      start(engine, saved)
        .then((m) => (here ? open(m) : m.enemy.close()))
        .catch(() => here && setNotice('無法接續上次的對戰。'))
        .finally(() => here && setBusy(''));
    }
    return () => {
      here = false;
      enemy.current?.close();
    };
  }, [engine, saved, open]);

  const links = (
    <>
      {league && <button type="button" onClick={() => go('#')}>聯賽</button>}
      <button type="button" onClick={() => go('#learn')}>教學</button>
      <button type="button" onClick={() => go('#replay')}>看重播</button>
      <button type="button" onClick={() => setHelp(true)}>規則</button>
    </>
  );
  const dialog = help && <Help rules={rules} onClose={() => setHelp(false)} />;

  if (busy) return <p className="boot" role="status">{busy}</p>;
  if (!match || !map) {
    return (
      <>
        <Setup
          {...{ engine, rules, links, go }}
          first={saved}
          message={notice}
          onStart={async (save) => {
            const m = await start(engine, save);
            // 自己的檔案不會存下來，重新整理後無法接續。
            store(isLocal(save.enemy) ? null : save);
            setNotice('');
            open(m);
          }}
        />
        {dialog}
      </>
    );
  }

  const { state, save } = match;
  const resolve = async (orders: Order[]) => {
    const r = engine.step(orders, await match.enemy.turn(engine.turnInput('blue')));
    const next = { ...save, turns: [...save.turns, orders] };
    if (!isLocal(save.enemy)) store(next);
    const log = [{ turn: r.state.turn, lines: logLines(r.events) }, ...match.log];
    return { events: r.events, commit: () => setMatch({ ...match, save: next, state: r.state, log }) };
  };
  const leave = () => {
    store(null);
    open(null);
  };
  return (
    <>
      <Battle
        {...{ engine, rules, map, state, links, resolve }}
        log={match.log}
        maxTurns={rules.max_turns}
        title={`對${botName(save.enemy)}`}
        finished={state.outcome !== null}
        top={state.outcome && <Result state={state} />}
        bottom={<p className="fine">種子 {save.seed}，狀態雜湊 {state.hash}</p>}
        finishedFooter={
          <>
            <button type="button" onClick={() => {
              openLocal(engine.saveReplay());
              go('#replay-file');
            }}>看重播與戰報</button>
            <button type="button" className="main" onClick={leave}>再玩一場</button>
          </>
        }
        quitLabel="放棄"
        onQuit={leave}
      />
      {dialog}
    </>
  );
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
  engine: Engine;
  rules: Rules;
  links: ReactNode;
  go: (route: string) => void;
  /** 上一場的設定。 */
  first: Save | null;
  message: string;
  onStart: (save: Save) => Promise<void>;
}

const HUMAN = 'human';

function Setup({ engine, rules, links, go, first, message, onStart }: SetupProps) {
  const [mapId, setMapId] = useState(first?.map ?? 'valley');
  const map = useMemo(() => engine.map(mapText(mapId)), [engine, mapId]);
  const [force, setForce] = useState<Placement[]>(first?.force ?? map.suggested);
  const [red, setRed] = useState(HUMAN);
  const [blue, setBlue] = useState(first && !isLocal(first.enemy) ? first.enemy : 'recruit');
  const [seed, setSeed] = useState('1');
  const [brush, setBrush] = useState<Kind | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [notice, setNotice] = useState(message);
  const [running, setRunning] = useState<{ turn: number; stop: AbortController } | null>(null);
  useEffect(() => () => running?.stop.abort(), [running?.stop]);

  const human = red === HUMAN;
  const cost = (k: Kind) => rules.kinds.find((r) => r.kind === k)!.cost;
  const spent = force.reduce((sum, p) => sum + cost(p.kind), 0);
  const left = rules.budget - spent;
  const chosen = selected === null ? undefined : force[selected];

  const pick = (at: Cell) => {
    if (!human || running) return;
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

  const changeMap = (id: string) => {
    setMapId(id);
    setForce(engine.map(mapText(id)).suggested);
    setSelected(null);
  };

  const begin = async () => {
    const stop = new AbortController();
    setNotice('');
    setRunning({ turn: 0, stop });
    try {
      if (human) {
        const random = crypto.getRandomValues(new Uint32Array(1))[0]!;
        await onStart({ engine: rules.engine, map: mapId, enemy: blue, force, seed: random, turns: [] });
        return;
      }
      const number = Number(seed);
      if (!/^\d+$/.test(seed) || number > 0xffffffff) throw new Error('種子必須是 0 到 4294967295 的整數。');
      const onTurn = (turn: number) => setRunning({ turn, stop });
      const file = await duel(engine, mapText(mapId), number, [red, blue], onTurn, stop.signal);
      openLocal(file);
      go('#replay-file');
    } catch (e) {
      const mine = isLocal(red) || isLocal(blue);
      const check = mine && !stop.signal.aborted ? '詳細原因請用 cargo wargame run 確認。' : '';
      setNotice(stop.signal.aborted ? '已取消。' : `${(e as Error).message}${check}`);
      setRunning(null);
    }
  };

  const scene: Scene = {
    map,
    state: null,
    force: human ? force : [],
    orders: new Map(),
    selected,
    reach: [],
    targets: [],
    overlays: [],
    maxHp: hpTable(rules),
  };
  return (
    <div className="app">
      <header>
        <h1>練兵場</h1>
        <div className="links">{links}</div>
      </header>
      <Board scene={scene} playback={null} onPlaybackEnd={() => {}} onPick={pick} />
      <aside>
        <p>第一次玩？先上<button type="button" className="link" onClick={() => go('#learn')}>五堂課</button>，每堂只要幾分鐘。</p>
        <section>
          <h2>地圖</h2>
          <div className="commands" role="group" aria-label="地圖">
            {MAPS.map((m) => (
              <button type="button" key={m.id} aria-pressed={m.id === mapId} onClick={() => changeMap(m.id)}>
                {m.name} <small>{m.size}</small>
              </button>
            ))}
          </div>
        </section>
        <Picker title="藍軍：你的對手" value={blue} onPick={setBlue} onError={setNotice} />
        <Picker title="紅軍：誰來指揮" value={red} onPick={setRed} onError={setNotice} human />
        {(isLocal(red) || isLocal(blue)) && (
          <p className="hint">你的檔案只在這個瀏覽器執行，不會上傳。瀏覽器無法計算運算量，只限制每回合 2 秒，正式結果以 <code>cargo wargame run</code> 為準。</p>
        )}
        {!human && (
          <section>
            <h2><label htmlFor="seed">種子</label></h2>
            <input id="seed" inputMode="numeric" value={seed} onChange={(e) => setSeed(e.target.value.trim())} />
            <p className="hint">相同的程式、地圖與種子，結果永遠相同，也和本機的 <code>--seed</code> 一致。</p>
          </section>
        )}
        {human && (
          <section>
            <h2>編組，剩餘預算 {left}</h2>
            <p>已經排好一組建議部隊，可以直接開始。想調整的話，選兵種後點紅框內的空格；點棋子再點空格可以換位置。</p>
            <ul className="kinds">
              {rules.kinds.map((k) => (
                <li key={k.kind}>
                  <button type="button" aria-pressed={brush === k.kind} disabled={left < k.cost} onClick={() => {
                    setBrush(brush === k.kind ? null : k.kind);
                    setSelected(null);
                  }}>
                    <b>{KIND[k.kind].name}</b>
                    <span>{k.cost}</span>
                    <small>{KIND[k.kind].note}</small>
                  </button>
                </li>
              ))}
            </ul>
            <div className="commands">
              <button type="button" disabled={!chosen} onClick={() => {
                setForce(force.filter((_, i) => i !== selected));
                setSelected(null);
              }}>
                {chosen ? `移除${KIND[chosen.kind].name}` : '移除選取的'}
              </button>
              <button type="button" disabled={force.length === 0} onClick={() => {
                setForce([]);
                setSelected(null);
              }}>全部清空</button>
              <button type="button" onClick={() => {
                setForce(map.suggested);
                setSelected(null);
              }}>建議部隊</button>
            </div>
          </section>
        )}
      </aside>
      <footer>
        <p role="status">{running ? runningText(human, running.turn) : notice}</p>
        {running && !human && <button type="button" onClick={() => running.stop.abort()}>取消</button>}
        <button type="button" className="main" disabled={running !== null || (human && force.length === 0)} onClick={() => void begin()}>
          開始對戰
        </button>
      </footer>
    </div>
  );
}

const runningText = (human: boolean, turn: number) =>
  human || turn === 0 ? '正在載入指揮官…' : `第 ${turn} 回合，打完就會開啟重播…`;

interface PickerProps {
  title: string;
  value: string;
  onPick: (id: string) => void;
  onError: (why: string) => void;
  /** 可以選擇自己下令。 */
  human?: boolean;
}

function Picker({ title, value, onPick, onError, human = false }: PickerProps) {
  const [program, setProgram] = useState(!human);
  const choose = async (file: File | undefined) => {
    if (!file) return;
    if (file.size > MAX_WASM_BYTES) return onError('bot.wasm 不能超過 1 MB。');
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (String(bytes.slice(0, 4)) !== '0,97,115,109') return onError('這不是 WASM 檔案。');
    onError('');
    onPick(addLocal(file.name, bytes));
  };
  return (
    <section role="group" aria-label={title}>
      <h2>{title}</h2>
      {human && (
        <div className="commands">
          <button type="button" aria-pressed={!program} onClick={() => {
            setProgram(false);
            onPick(HUMAN);
          }}>我自己下令</button>
          <button type="button" aria-pressed={program} onClick={() => {
            setProgram(true);
            onPick('staff');
          }}>交給程式</button>
        </div>
      )}
      {program && (
        <>
          <ul className="roster">
            {BUILTIN.map((b) => (
              <li key={b.id}>
                <button type="button" aria-pressed={value === b.id} onClick={() => onPick(b.id)}>
                  <b>{b.name}</b>
                  <small>{b.note}</small>
                </button>
              </li>
            ))}
          </ul>
          <label className="file">
            {isLocal(value) ? `使用 ${botName(value)}，可以再換一個：` : '或使用自己的 bot.wasm：'}
            <input type="file" accept=".wasm" aria-label={`${title}，選擇 bot.wasm`} onChange={(e) => void choose(e.target.files?.[0])} />
          </label>
        </>
      )}
    </section>
  );
}
