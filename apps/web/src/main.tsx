import { useCallback, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Arena } from './arena';
import { Engine } from './engine';
import { Learn } from './lessons';
import { ReplayPage } from './replay';
import './style.css';

/** `#replay-<編號>-<回合>` 是每場的固定網址；`#replay` 是選單；
 * `#learn-<課>` 是教學；其他都是練兵場。 */
function Root({ engine }: { engine: Engine }) {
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
    return <ReplayPage key={id ?? ''} engine={engine} id={id ?? null} startTurn={Number(turn) || 0} go={go} />;
  }
  if (page === '#learn') return <Learn engine={engine} number={Number(id) || null} go={go} />;
  return <Arena engine={engine} go={go} />;
}

const root = createRoot(document.getElementById('root')!);
root.render(<p className="boot">正在載入規則引擎…</p>);
Engine.load().then(
  (engine) => root.render(<Root engine={engine} />),
  (error: unknown) =>
    root.render(<p className="boot">無法載入規則引擎。請換一個較新的瀏覽器再試。（{String(error)}）</p>),
);
