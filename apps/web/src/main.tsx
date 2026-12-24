import { useCallback, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Arena } from './arena';
import { Engine } from './engine';
import { BotPage, Home, RankPage } from './league';
import { type League, loadLeague } from './league-data';
import { Learn } from './lessons';
import { ReplayPage } from './replay';
import './style.css';

/** `#replay-<編號>-<回合>` 是每場的固定網址；`#replay` 是選單；
 * `#learn-<課>` 是教學；`#arena` 是練兵場；`#rank` 是排行榜；`#bot-<編號>` 是指揮官。
 * 其他都是聯賽首頁，還沒有比賽結果時則是練兵場。 */
function Root({ engine, league }: { engine: Engine; league: League | null }) {
  const [route, setRoute] = useState(() => location.hash);
  useEffect(() => {
    const change = () => setRoute(location.hash);
    addEventListener('hashchange', change);
    return () => removeEventListener('hashchange', change);
  }, []);
  const go = useCallback((to: string) => {
    location.hash = to;
    setRoute(to);
  }, []);
  const [page, id, turn] = route.split('-');
  if (page === '#replay') {
    const game = league?.day.games.find((g) => g.replay === id);
    const title = game ? game.sides.map((s) => league!.day.players[s]!.name).join(' 對 ') : null;
    return <ReplayPage key={id ?? ''} engine={engine} id={id ?? null} startTurn={Number(turn) || 0} title={title} go={go} />;
  }
  if (page === '#learn') return <Learn engine={engine} number={Number(id) || null} go={go} />;
  if (league && page !== '#arena') {
    if (page === '#rank') return <RankPage league={league} go={go} />;
    // 帳號可以含有連字號。
    if (page === '#bot') return <BotPage key={route} league={league} id={route.slice('#bot-'.length)} go={go} />;
    return <Home engine={engine} league={league} go={go} />;
  }
  return <Arena engine={engine} league={league !== null} go={go} />;
}

const root = createRoot(document.getElementById('root')!);
root.render(<p className="boot">正在載入規則引擎…</p>);
Promise.all([Engine.load(), loadLeague()]).then(
  ([engine, league]) => root.render(<Root engine={engine} league={league} />),
  (error: unknown) =>
    root.render(<p className="boot">無法載入規則引擎。請換一個較新的瀏覽器再試。（{String(error)}）</p>),
);
