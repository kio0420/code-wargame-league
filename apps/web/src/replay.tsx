import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Board, type Playback, type Scene } from './board';
import type { Engine, Frame, Kind, ReplayInfo, Side, View } from './engine';
import { MAPS, mapName } from './maps';
import { SAMPLES, fetchReplay } from './samples';
import { describe, FORFEIT, type LogLine, SIDE } from './text';

interface Props {
  engine: Engine;
  /** `null` 是選單，`file` 是剛從電腦開啟的檔案。 */
  id: string | null;
  startTurn: number;
  /** 聯賽場次的雙方名稱。 */
  title: string | null;
  go: (route: string) => void;
}

export const openFile = (engine: Engine, bytes: Uint8Array) =>
  engine.openReplay(bytes, MAPS.map((m) => ({ id: m.id, map: m.text })));

/** 最近從電腦開啟的檔案。只留在記憶體，不會上傳。 */
let localFile: Uint8Array | null = null;
/** 接著前往 `#replay-file` 就會播放它。 */
export function openLocal(file: Uint8Array) {
  localFile = file;
}

export function ReplayPage({ engine, id, startTurn, title, go }: Props) {
  const [info, setInfo] = useState<ReplayInfo | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    if (id === null) return;
    let current = true;
    const bytes = id === 'file'
      ? localFile ? Promise.resolve(localFile) : Promise.reject(new Error('請重新選擇重播檔。'))
      : fetchReplay(id);
    bytes
      .then((b) => {
        if (!current) return;
        const opened = openFile(engine, b);
        if (id !== 'file' && opened.id !== id) throw new Error('檔案內容和網址的編號不符，可能被更動過。');
        setInfo(opened);
      })
      .catch((e: unknown) => current && setError(e instanceof Error ? e.message : String(e)));
    return () => {
      current = false;
    };
  }, [engine, id]);

  const choose = async (file: File | undefined) => {
    if (!file) return;
    if (file.size > 256 * 1024) return setError('這不是重播檔。');
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      const opened = openFile(engine, bytes);
      localFile = bytes;
      if (id !== 'file') return go('#replay-file');
      setInfo(opened);
      setError('');
    } catch (e) {
      setError((e as Error).message);
    }
  };

  if (info) return <Player key={info.id} engine={engine} info={info} id={id!} startTurn={startTurn} title={title} go={go} />;
  return (
    <main className="menu">
      <h1>看重播</h1>
      {error && <p className="warn" role="alert">{error}</p>}
      {id !== null && !error ? <p>正在重算這場對戰…</p> : (
        <>
          <section>
            <h2>示範戰役</h2>
            <ul className="kinds">
              {SAMPLES.map((s) => (
                <li key={s.id}>
                  <button type="button" onClick={() => go(`#replay-${s.id}`)}>
                    <b>{s.title}</b>
                    <small>{s.note}</small>
                  </button>
                </li>
              ))}
            </ul>
          </section>
          <section>
            <h2>開啟自己的重播</h2>
            <p>在練兵場打完一場，就能直接看重播。在本機對戰時，可以加上 <code>--replay 檔名.cwr</code>，再從這裡開啟。檔案只在你的瀏覽器裡讀取，不會上傳。</p>
            <input type="file" accept=".cwr" aria-label="選擇重播檔" onChange={(e) => void choose(e.target.files?.[0])} />
          </section>
          <button type="button" onClick={() => go('#arena')}>去練兵場</button>
        </>
      )}
    </main>
  );
}

const VIEWS: { id: View; name: string }[] = [
  { id: 'all', name: '全知' },
  { id: 'red', name: '紅軍' },
  { id: 'blue', name: '藍軍' },
];

type Overlay = 'none' | 'supply' | 'sight' | 'threat' | 'control';
const OVERLAYS: { id: Overlay; name: string; hint: string }[] = [
  { id: 'none', name: '不顯示', hint: '選一項，在地圖上標出範圍。' },
  { id: 'supply', name: '補給', hint: '有補給的格子。單方視角只估計自己的範圍。' },
  { id: 'sight', name: '視野', hint: '看得到的格子。' },
  { id: 'threat', name: '威脅', hint: '單位在目前位置打得到的格子。' },
  { id: 'control', name: '控制區', hint: '附近戰力較強的一方控制這一格。越近、生命越多，戰力越強。' },
];
const SPEEDS = [1, 2, 4];
/** 內嵌在其他網頁裡時，這裡的網址別人打不開。 */
const EMBEDDED = window.self !== window.top;

function Player({ engine, info, id, startTurn, title, go }: Omit<Props, 'id'> & { id: string; info: ReplayInfo }) {
  const last = info.turns.length - 1;
  const [turn, setTurn] = useState(() => Math.min(Math.max(0, Math.trunc(startTurn)), last));
  const [view, setView] = useState<View>('all');
  const [overlay, setOverlay] = useState<Overlay>('none');
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [playback, setPlayback] = useState<Playback | null>(null);
  const [notice, setNotice] = useState('');
  /** 戰報會透露結果，所以看完之前先收起來。 */
  const [open, setOpen] = useState(turn === last);
  useEffect(() => {
    if (turn === last) setOpen(true);
  }, [turn, last]);

  const maxHp = useMemo(
    () => Object.fromEntries(engine.rules().kinds.map((k) => [k.kind, k.hp])) as Record<Kind, number>,
    [engine],
  );
  const frame: Frame = useMemo(() => engine.frame(turn, view), [engine, turn, view]);
  const lines = useMemo(
    () => frame.events.map((e) => describe(e, view === 'all' ? null : view)).filter((l): l is LogLine => l !== null),
    [frame, view],
  );
  const { moments } = info.report;
  const moment = moments.find((m) => turn > m.from && turn <= m.to);

  // 網址跟著回合改變，可以直接分享某個時刻。播放中不更新，避免塞滿瀏覽紀錄。
  useEffect(() => {
    if (playing || id === 'file') return;
    try {
      history.replaceState(null, '', `#replay-${id}${turn ? `-${turn}` : ''}`);
    } catch {
      // 內嵌在其他網頁裡時可能不允許，不影響播放。
    }
  }, [id, turn, playing]);

  const jump = (to: number) => {
    setPlaying(false);
    setPlayback(null);
    setTurn(Math.min(Math.max(0, to), last));
    setNotice('');
  };

  // 每回合先停一下看清楚局面，再播放下一回合的行動。
  useEffect(() => {
    if (!playing || playback) return;
    if (turn >= last) return setPlaying(false);
    const timer = setTimeout(() => {
      setPlayback({ before: frame.state, events: engine.frame(turn + 1, view).events, speed });
    }, 450 / speed);
    return () => clearTimeout(timer);
  }, [playing, playback, turn, last, frame, engine, view, speed]);
  const finish = useCallback(() => {
    setPlayback(null);
    setTurn((t) => t + 1);
  }, []);

  const toggle = () => {
    if (playing) {
      setPlaying(false);
      setPlayback(null);
      return;
    }
    if (turn >= last) setTurn(0);
    setPlaying(true);
  };

  const scene: Scene = useMemo(() => {
    const areas = overlay === 'none' ? null : overlay === 'supply' ? frame.state.supply : frame.overlays[overlay];
    return {
      map: info.info,
      state: frame.state,
      force: [],
      orders: new Map(),
      selected: null,
      reach: [],
      targets: [],
      overlays: areas ? [{ side: 'red', cells: areas[0] }, { side: 'blue', cells: areas[1] }] : [],
      maxHp,
    };
  }, [info, frame, overlay, maxHp]);

  const share = async () => {
    const url = location.href;
    try {
      await navigator.clipboard.writeText(url);
      setNotice('已複製這個回合的網址。');
    } catch {
      setNotice(url);
    }
  };

  const [red, blue] = info.turns[turn]!.scores;
  // 跳到關鍵時刻開始之前，按播放就能看到經過。
  const before = moments.filter((m) => m.from < turn).at(-1);
  const after = moments.find((m) => m.from > turn);
  return (
    <div className="app">
      <header>
        <h1>{title ?? `重播：${mapName(info.map)}`}</h1>
        <div className="score">
          <span>第 {turn} / {last} 回合</span>
          <span className="red">紅軍 {red}</span>
          <span className="blue">藍軍 {blue}</span>
        </div>
        <button type="button" onClick={() => go('#replay')}>其他重播</button>
      </header>

      <Board scene={scene} playback={playback} onPlaybackEnd={finish} onPick={() => {}} overview />

      <aside>
        {turn === last && <Ending info={info} />}
        <Report info={info} current={moment} open={open} onOpen={setOpen} onJump={jump} />
        {moment && !open && (
          <section className="moment">
            <h2>關鍵時刻</h2>
            <p>{moment.text}</p>
          </section>
        )}
        <section>
          <h2>視角</h2>
          <div className="commands" role="group" aria-label="視角">
            {VIEWS.map((v) => (
              <button type="button" key={v.id} aria-pressed={v.id === view} onClick={() => {
                setPlayback(null);
                setView(v.id);
              }}>{v.name}</button>
            ))}
          </div>
        </section>
        <section>
          <h2>標出範圍</h2>
          <div className="commands" role="group" aria-label="標出範圍">
            {OVERLAYS.map((o) => (
              <button type="button" key={o.id} aria-pressed={o.id === overlay} onClick={() => setOverlay(o.id)}>{o.name}</button>
            ))}
          </div>
          <p className="hint">
            {OVERLAYS.find((o) => o.id === overlay)!.hint}
            {overlay !== 'none' && '紅軍是往右上的斜線，藍軍是往右下的斜線。'}
          </p>
        </section>
        <section className="turn" aria-live={playing ? 'off' : 'polite'}>
          <h2>{turn === 0 ? '開局' : `第 ${turn} 回合`}</h2>
          {lines.length === 0
            ? <p>{turn === 0 ? '雙方完成部署。按播放開始。' : '沒有戰鬥或占領。'}</p>
            : <ul>{lines.map((l, i) => <li key={i} className={l.tone}>{l.text}</li>)}</ul>}
        </section>
        <Diagnosis info={info} />
        <section>
          <h2>驗證</h2>
          <p className="hint">瀏覽器已經用同一套規則重算整場，每 10 回合的紀錄都相符。</p>
          <p className="fine">編號 {info.id}<br />種子 {info.seed}，狀態雜湊 {frame.state.hash}</p>
        </section>
      </aside>

      <footer className="player">
        {notice && <p role="status">{notice}</p>}
        <Timeline info={info} turn={turn} onChange={jump} />
        <button type="button" className="turns" disabled={turn === 0} onClick={() => jump(turn - 1)}>上一回合</button>
        <button type="button" className="turns main" onClick={toggle}>{playing ? '暫停' : '播放'}</button>
        <button type="button" className="turns" disabled={turn === last} onClick={() => jump(turn + 1)}>下一回合</button>
        <button type="button" disabled={before === undefined} onClick={() => jump(before!.from)}>前一時刻</button>
        <button type="button" disabled={after === undefined} onClick={() => jump(after!.from)}>後一時刻</button>
        <button type="button" onClick={() => setSpeed(SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length]!)}>速度 {speed}×</button>
        {id !== 'file' && !EMBEDDED && <button type="button" onClick={() => void share()}>複製網址</button>}
      </footer>
    </div>
  );
}

interface ReportProps {
  info: ReplayInfo;
  current: ReplayInfo['report']['moments'][number] | undefined;
  open: boolean;
  onOpen: (open: boolean) => void;
  onJump: (turn: number) => void;
}

function Report({ info, current, open, onOpen, onJump }: ReportProps) {
  const { headline, moments } = info.report;
  return (
    <details open={open} onToggle={(e) => onOpen(e.currentTarget.open)}>
      <summary>戰報{!open && <small>（會透露結果）</small>}</summary>
      <p>{headline}</p>
      {moments.length > 0 ? (
        <ol className="moments" aria-label="關鍵時刻">
          {moments.map((m) => (
            <li key={m.from}>
              <button type="button" aria-current={m === current} onClick={() => onJump(m.from)}>{m.text}</button>
            </li>
          ))}
        </ol>
      ) : <p className="hint">雙方差距沒有明顯變化，沒有關鍵時刻。</p>}
    </details>
  );
}

function Diagnosis({ info }: { info: ReplayInfo }) {
  return (
    <details>
      <summary>給作者的診斷</summary>
      {info.report.diagnosis.map((lines, i) => (
        <div key={i} className="diagnosis">
          <h3>{SIDE[i ? 'blue' : 'red']}</h3>
          <ul>{lines.map((line) => <li key={line}>{line}</li>)}</ul>
        </div>
      ))}
    </details>
  );
}

/**
 * 時間軸。上排是紅軍的損失（方形），下排是藍軍的損失（圓形）。
 * 中間的曲線是優勢，往上是紅軍領先；只畫到目前的回合，不透露之後的發展。
 */
function Timeline({ info, turn, onChange }: { info: ReplayInfo; turn: number; onChange: (turn: number) => void }) {
  const last = info.turns.length - 1;
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const draw = () => {
      const ratio = window.devicePixelRatio || 1;
      const [w, h] = [el.clientWidth, el.clientHeight];
      el.width = Math.round(w * ratio);
      el.height = Math.round(h * ratio);
      const ctx = el.getContext('2d')!;
      ctx.scale(ratio, ratio);
      const at = (n: number) => 8 + (n / Math.max(1, last)) * (w - 16);
      const middle = h / 2;
      const { advantage, moments } = info.report;
      ctx.fillStyle = 'rgba(241,234,214,.13)';
      for (const m of moments) ctx.fillRect(at(m.from), 0, at(m.to) - at(m.from), h);
      const most = Math.max(200, ...advantage.map(Math.abs));
      const height = (n: number) => (advantage[n]! / most) * (middle - 10);
      for (const [color, side] of [['#e06a5e', 1], ['#6fa8e0', -1]] as const) {
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.moveTo(at(0), middle);
        for (let n = 0; n <= turn; n++) ctx.lineTo(at(n), middle - side * Math.max(0, side * height(n)));
        ctx.lineTo(at(turn), middle);
        ctx.fill();
      }
      ctx.fillStyle = '#66736a';
      ctx.fillRect(8, middle - 0.5, w - 16, 1);
      info.turns.forEach((t, n) => {
        const x = at(n);
        
        const size = (lost: number) => 4 + Math.min(lost, 3);
        if (t.lost[0]) {
          ctx.fillStyle = '#e06a5e';
          ctx.fillRect(x - size(t.lost[0]) / 2, 6 - size(t.lost[0]) / 2, size(t.lost[0]), size(t.lost[0]));
        }
        if (t.lost[1]) {
          ctx.fillStyle = '#6fa8e0';
          ctx.beginPath();
          ctx.arc(x, h - 6, size(t.lost[1]) / 2 + 0.4, 0, 7);
          ctx.fill();
        }
      });
    };
    const watch = new ResizeObserver(draw);
    watch.observe(el);
    return () => watch.disconnect();
  }, [info, last, turn]);
  return (
    <div className="timeline">
      <canvas ref={canvas} aria-hidden="true" />
      <input
        type="range"
        min={0}
        max={last}
        value={turn}
        aria-label="回合"
        aria-valuetext={`第 ${turn} 回合`}
        disabled={last === 0}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <small>曲線往上是紅軍占優，往下是藍軍占優。方塊與圓點是紅、藍軍的損失，亮底是關鍵時刻。</small>
    </div>
  );
}

function Ending({ info }: { info: ReplayInfo }) {
  const [red, blue] = info.turns[info.turns.length - 1]!.scores;
  const failed = (['red', 'blue'] as Side[]).filter((_, i) => info.forfeits[i]);
  const why = failed.length
    ? failed.map((s) => `${SIDE[s]}的程式${FORFEIT[info.forfeits[s === 'red' ? 0 : 1]!]}。`).join('')
    : info.outcome?.by === 'headquarters'
      ? `${SIDE[info.winner!]}守住了敵方總部。`
      : info.winner
        ? `時間到，${SIDE[info.winner]}分數較高。`
        : '雙方分數差距不到 2%。';
  return (
    <section className={`result ${info.winner ?? 'draw'}`}>
      <h2>{info.winner ? `${SIDE[info.winner]}獲勝` : '平手'}</h2>
      <p>{why}紅軍 {red} 分，藍軍 {blue} 分。</p>
    </section>
  );
}
