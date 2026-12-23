import { createRoot } from 'react-dom/client';
import { App } from './app';
import { Engine } from './engine';
import './style.css';

const root = createRoot(document.getElementById('root')!);
root.render(<p className="boot">正在載入規則引擎…</p>);
Engine.load().then(
  (engine) => root.render(<App engine={engine} />),
  (error: unknown) =>
    root.render(<p className="boot">無法載入規則引擎。請換一個較新的瀏覽器再試。（{String(error)}）</p>),
);
