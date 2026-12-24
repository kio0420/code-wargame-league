import { useCallback, useEffect, useMemo, useState } from 'react';
import examples from '../../../sdk/rust/examples/lessons.rs?raw';
import { Battle, type Log, logLines } from './battle';
import type { Engine, LessonStart, Order, Rules, State } from './engine';
import { Help } from './help';

interface Lesson {
  title: string;
  goal: string;
  tips: string[];
  /** 過關後的重點。 */
  learned: string;
}

/** 地圖、部隊與過關條件在 crates/game-wasm/src/lesson.rs。 */
const LESSONS: Lesson[] = [
  {
    title: '移動與占城',
    goal: '5 回合內占領兩座城市。',
    tips: [
      '點紅軍棋子，再點亮起的格子，就會排好移動。',
      '道路最省力，山地最慢。裝甲繞路走道路，比翻山快得多。',
      '按「結束回合」，命令才會執行。',
    ],
    learned: '單位站上城市就取得控制，離開後仍然是你的。每座城市每回合 2 分，也是補給的來源。',
  },
  {
    title: '攻擊與地形',
    goal: '4 回合內殲滅森林裡的藍軍步兵。',
    tips: [
      '砲兵射程 3，現在就打得到。選砲兵，再點紅框內的藍軍。',
      '裝甲和步兵要先走到旁邊，下一回合才能打。',
      '選了攻擊會先顯示預估傷害。森林讓步兵的防禦變成 140%。',
    ],
    learned: '砲兵在移動之前開火，躲不掉；近戰在移動之後。待命的單位不會還手，所以先出手很重要。集中打同一個目標，才能盡快減少敵軍。',
  },
  {
    title: '猜對手的下一步',
    goal: '5 回合內殲滅沿道路前進的砲兵。',
    tips: [
      '雙方同時行動。這門砲兵每回合沿道路往左走 2 格，先觀察一兩回合。',
      '近戰打的是格子，不是單位。打它現在的位置會落空。',
      '選單位後按「攻擊格子」，點它「將會走到」的空格。',
    ],
    learned: '近戰在移動之後結算，所以要打對手會去的地方。反過來說，你的行動太好猜，對手也會這樣打你。站在路中間擋住它，也是一種解法。',
  },
  {
    title: '架橋與斷補給',
    goal: '6 回合內，讓兩個藍軍步兵都連續斷補給 2 回合。',
    tips: [
      '藍軍右邊只有一條路通往總部。按「補給範圍」可以看自己的補給。',
      '選工兵按「架橋」，再點旁邊的河流。橋下一回合才能走。',
      '橋好了以後，讓偵察兵過橋，站到右邊河流中間的道路上。',
    ],
    learned: '敵軍站在補給線上就會擋住它。連續 2 回合後攻擊降為 70%，第 4 回合起每回合損失生命。不必打贏，也能讓敵軍垮掉。',
  },
  {
    title: '迷霧與總部',
    goal: '15 回合內占領藍軍總部，並守住 2 個回合。',
    tips: [
      '變暗的地方看不到敵軍。偵察視野 6 格，讓它走在前面，但別讓它單獨作戰。',
      '城市裡的步兵防禦是 160%，要用砲兵配合好幾個單位一起打。',
      '守軍被殲滅後，派單位站上總部，連續 2 個回合結束時都要有人在。',
    ],
    learned: '你已經學會所有基本規則。真正的對戰裡，對手也會占城、切補給、猜你的下一步。',
  },
];

const code = (n: number) => {
  const part = examples.split(/^\/\/ 第 \d 課\n/m)[n] ?? '';
  return part.trim();
};

const KEY = 'code-wargame-lessons-1';
function loadDone(): number[] {
  try {
    const done: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(done) ? done.filter((n) => typeof n === 'number') : [];
  } catch {
    return [];
  }
}
function markDone(n: number) {
  try {
    localStorage.setItem(KEY, JSON.stringify([...new Set([...loadDone(), n])].sort()));
  } catch {
    // 存不了只是不會記得進度。
  }
}

export function Learn({ engine, number, go }: { engine: Engine; number: number | null; go: (route: string) => void }) {
  const rules = useMemo(() => engine.rules(), [engine]);
  const [help, setHelp] = useState(false);
  const page = number !== null && LESSONS[number - 1]
    ? <Play key={number} {...{ engine, rules, number, go }} onHelp={() => setHelp(true)} />
    : <Menu go={go} onHelp={() => setHelp(true)} />;
  return (
    <>
      {page}
      {help && <Help rules={rules} onClose={() => setHelp(false)} />}
    </>
  );
}

const GUIDE = 'https://github.com/kio0420/code-wargame-league/blob/main/sdk/README.md';

function Menu({ go, onHelp }: { go: (route: string) => void; onHelp: () => void }) {
  const done = loadDone();
  const next = LESSONS.findIndex((_, i) => !done.includes(i + 1)) + 1;
  return (
    <main className="menu">
      <h1>教學</h1>
      <section>
        <h2>五堂課，親自下令學規則</h2>
        <ol className="kinds">
          {LESSONS.map((l, i) => (
            <li key={l.title}>
              <button type="button" aria-current={i + 1 === next} onClick={() => go(`#learn-${i + 1}`)}>
                <b>{i + 1}. {l.title}</b>
                <span>{done.includes(i + 1) ? '已過關' : ''}</span>
                <small>{l.goal}</small>
              </button>
            </li>
          ))}
        </ol>
        <div className="commands">
          <button type="button" onClick={onHelp}>完整規則</button>
          <button type="button" onClick={() => go('#arena')}>去練兵場</button>
        </div>
      </section>
      <section>
        <h2>寫成程式</h2>
        <p>聯賽裡由你寫的「指揮官程式」下令。用 Rust 或 AssemblyScript（語法和 TypeScript 幾乎一樣）都可以，SDK 已經準備好尋路、視野、補給與影響力。</p>
        <p>下載專案後，建立範本、編譯，再和「新兵」打第一場：</p>
        <pre>{`cargo wargame new my-name\ncargo wargame build my-name\ncargo wargame run bots/my-name/bot.wasm builtin:recruit`}</pre>
        <p>編譯出來的 <code>bots/my-name/bot.wasm</code> 也可以在練兵場打開，直接看它打、或親自和它對戰。</p>
        <p><a href={GUIDE} target="_blank" rel="noreferrer">十分鐘新手教學</a>有完整步驟與所有工具。</p>
      </section>
    </main>
  );
}

interface PlayProps {
  engine: Engine;
  rules: Rules;
  number: number;
  go: (route: string) => void;
  onHelp: () => void;
}

interface Progress {
  start: LessonStart;
  state: State;
  log: Log;
  passed: boolean | null;
  /** 重來時換一個值，清掉畫面上的選取與命令。 */
  attempt: number;
}

function Play({ engine: shared, rules, number, go, onHelp }: PlayProps) {
  const [engine] = useState(() => shared.fork());
  const lesson = LESSONS[number - 1]!;
  const begin = useCallback((attempt: number): Progress => {
    const start = engine.lesson(number);
    return { start, state: start.state, log: [], passed: null, attempt };
  }, [engine, number]);
  const [now, setNow] = useState(() => begin(0));
  const { start, state, passed } = now;
  useEffect(() => {
    if (passed) markDone(number);
  }, [passed, number]);

  const resolve = async (orders: Order[]) => {
    const r = engine.step(orders);
    const log = [{ turn: r.state.turn, lines: logLines(r.events) }, ...now.log];
    return { events: r.events, commit: () => setNow({ ...now, state: r.state, log, passed: r.passed }) };
  };
  const retry = () => setNow(begin(now.attempt + 1));

  return (
    <Battle
      key={now.attempt}
      {...{ engine, rules, state, resolve }}
      map={start.map}
      log={now.log}
      maxTurns={start.turns}
      title={`第 ${number} 課：${lesson.title}`}
      overview
      finished={passed !== null}
      links={
        <>
          <button type="button" onClick={() => go('#learn')}>所有課程</button>
          <button type="button" onClick={onHelp}>規則</button>
        </>
      }
      top={passed === null ? (
        <section className="lesson">
          <h2>目標</h2>
          <p>{lesson.goal}</p>
          <ol>{lesson.tips.map((t) => <li key={t}>{t}</li>)}</ol>
        </section>
      ) : passed ? (
        <section className="lesson result">
          <h2>過關了</h2>
          <p>{lesson.learned}</p>
          <h3>寫成程式</h3>
          <pre>{code(number)}</pre>
        </section>
      ) : (
        <section className="lesson result">
          <h2>差一點</h2>
          <p>目標是：{lesson.goal}再看一次提示：</p>
          <ol>{lesson.tips.map((t) => <li key={t}>{t}</li>)}</ol>
        </section>
      )}
      finishedFooter={
        <>
          <button type="button" className={passed ? '' : 'main'} onClick={retry}>再試一次</button>
          {passed && (
            <button type="button" className="main" onClick={() => go(number < LESSONS.length ? `#learn-${number + 1}` : '#arena')}>
              {number < LESSONS.length ? '下一課' : '去練兵場'}
            </button>
          )}
        </>
      }
      quitLabel="重來"
      onQuit={retry}
    />
  );
}
