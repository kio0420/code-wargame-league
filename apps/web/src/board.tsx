import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import type { Cell, Command, Enemy, GameEvent, Kind, MapInfo, Reach, Side, State, Terrain, Unit } from './engine';
import { center, key, nearestCell } from './hex';
import { KIND } from './text';

const COLOR: Record<Terrain, string> = {
  plain: '#d9cca4',
  road: '#d9cca4',
  forest: '#a9b27f',
  mountain: '#bb9f78',
  city: '#d0c3a6',
  river: '#86a9ad',
};
const INK = '#3b3424';
const SIDE_COLOR = { red: '#a92f24', blue: '#22548a' };

export interface Scene {
  map: MapInfo;
  state: State | null;
  /** 部署階段的棋子。 */
  force: { kind: Kind; at: Cell }[];
  orders: Map<number, Command>;
  selected: number | null;
  reach: Reach[];
  targets: Cell[];
  overlays: { side: Side; cells: Cell[] }[];
  maxHp: Record<Kind, number>;
}

export interface Playback {
  before: State;
  events: GameEvent[];
  /** 播放倍速，預設 1。 */
  speed?: number;
}

interface View {
  x: number;
  y: number;
  scale: number;
}

interface Props {
  scene: Scene;
  playback: Playback | null;
  onPlaybackEnd: () => void;
  onPick: (at: Cell) => void;
  /** 一開始顯示整張地圖，而不是己方總部。 */
  overview?: boolean;
}

const PHASE = { ranged: 450, step: 150, melee: 550 };

export function Board({ scene, playback, onPlaybackEnd, onPick, overview = false }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<View | null>(null);
  const { map } = scene;
  const size = useMemo(
    () => ({ w: Math.sqrt(3) * (map.width + 0.5), h: 1.5 * map.height + 0.5 }),
    [map],
  );

  const draw = useCallback(
    (clock: number | null) => {
      const el = canvas.current;
      const v = view.current;
      const ctx = el?.getContext('2d');
      if (!el || !v || !ctx) return;
      const ratio = el.width / Math.max(1, el.clientWidth);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, el.width, el.height);
      ctx.setTransform(v.scale * ratio, 0, 0, v.scale * ratio, v.x * ratio, v.y * ratio);
      paint(ctx, scene, size, playback && clock !== null ? { ...playback, clock } : null);
    },
    [scene, size, playback],
  );

  /** 讓地圖不會被拖出畫面。 */
  const clamp = useCallback(() => {
    const el = canvas.current;
    const v = view.current;
    if (!el || !v) return;
    const fit = Math.min(el.clientWidth / (size.w + 0.6), el.clientHeight / (size.h + 0.6));
    v.scale = Math.min(Math.max(v.scale, fit), Math.max(70, fit));
    const bound = (offset: number, room: number, length: number) => {
      const slack = room - length * v.scale;
      const pad = 0.3 * v.scale;
      return slack >= 0 ? slack / 2 : Math.min(pad, Math.max(slack - pad, offset));
    };
    v.x = bound(v.x, el.clientWidth, size.w);
    v.y = bound(v.y, el.clientHeight, size.h);
  }, [size]);

  const zoom = useCallback(
    (factor: number, x?: number, y?: number) => {
      const el = canvas.current;
      const v = view.current;
      if (!el || !v) return;
      const [px, py] = [x ?? el.clientWidth / 2, y ?? el.clientHeight / 2];
      const before = v.scale;
      v.scale *= factor;
      clampScaleKeeping(v, before, px, py, clamp);
      draw(null);
    },
    [clamp, draw],
  );

  // 換地圖時重設視角：以己方總部為中心，棋子至少要大到能點。
  useLayoutEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const fit = Math.min(el.clientWidth / (size.w + 0.6), el.clientHeight / (size.h + 0.6));
    const scale = overview ? fit : Math.max(fit, 23);
    const [cx, cy] = center(map.hq[0]);
    view.current = {
      scale,
      x: el.clientWidth / 2 - cx * scale,
      y: el.clientHeight / 2 - cy * scale,
    };
    clamp();
  }, [map, size, clamp, overview]);

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const resize = () => {
      const ratio = Math.min(window.devicePixelRatio || 1, 2.5);
      el.width = Math.round(el.clientWidth * ratio);
      el.height = Math.round(el.clientHeight * ratio);
      clamp();
      draw(null);
    };
    const watch = new ResizeObserver(resize);
    watch.observe(el);
    resize();
    return () => watch.disconnect();
  }, [clamp, draw]);

  useEffect(() => {
    if (!playback) return;
    const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const total = still ? 0 : duration(playback.events);
    const start = performance.now();
    let frame = 0;
    const tick = (now: number) => {
      const clock = (now - start) * (playback.speed ?? 1);
      if (clock >= total) return onPlaybackEnd();
      draw(Math.max(0, clock));
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [playback, draw, onPlaybackEnd]);

  // 拖曳平移、雙指縮放、點選。
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const touches = new Map<number, { x: number; y: number }>();
    let moved = 0;
    const spot = (e: { clientX: number; clientY: number }) => {
      const box = el.getBoundingClientRect();
      return { x: e.clientX - box.left, y: e.clientY - box.top };
    };
    const down = (e: PointerEvent) => {
      if (touches.size === 0) moved = 0;
      touches.set(e.pointerId, spot(e));
      el.setPointerCapture(e.pointerId);
    };
    const move = (e: PointerEvent) => {
      const old = touches.get(e.pointerId);
      const v = view.current;
      if (!old || !v) return;
      const now = spot(e);
      const other = [...touches].find(([id]) => id !== e.pointerId)?.[1];
      moved += Math.hypot(now.x - old.x, now.y - old.y);
      touches.set(e.pointerId, now);
      if (moved < 6) return;
      if (other) {
        const span = (p: { x: number; y: number }) => Math.hypot(p.x - other.x, p.y - other.y);
        zoom(span(now) / Math.max(1, span(old)), (now.x + other.x) / 2, (now.y + other.y) / 2);
      } else {
        v.x += now.x - old.x;
        v.y += now.y - old.y;
        clamp();
        draw(null);
      }
    };
    const up = (e: PointerEvent) => {
      const v = view.current;
      if (touches.delete(e.pointerId) && touches.size === 0 && moved < 6 && v && e.type === 'pointerup') {
        const p = spot(e);
        const at = nearestCell((p.x - v.x) / v.scale, (p.y - v.y) / v.scale, map.width, map.height);
        if (at) onPick(at);
      }
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const p = spot(e);
      zoom(Math.exp(-e.deltaY / 500), p.x, p.y);
    };
    el.addEventListener('pointerdown', down);
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
    el.addEventListener('wheel', wheel, { passive: false });
    return () => {
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      el.removeEventListener('wheel', wheel);
    };
  }, [map, zoom, clamp, draw, onPick]);

  return (
    <div className="board">
      <canvas ref={canvas} role="img" aria-label="戰場地圖。也可以用旁邊的部隊清單選取單位。" />
      <div className="zoom">
        <button type="button" onClick={() => zoom(1.35)} aria-label="放大地圖">＋</button>
        <button type="button" onClick={() => zoom(1 / 1.35)} aria-label="縮小地圖">－</button>
      </div>
    </div>
  );
}

function clampScaleKeeping(v: View, before: number, px: number, py: number, clamp: () => void) {
  const [x, y] = [(px - v.x) / before, (py - v.y) / before];
  const place = () => {
    v.x = px - x * v.scale;
    v.y = py - y * v.scale;
  };
  place();
  clamp(); // 先限制縮放倍率，再以實際倍率重新對準。
  place();
  clamp();
}

function moveSteps(events: GameEvent[]) {
  return Math.max(0, ...events.map((e) => (e.type === 'moved' ? e.steps.length - 1 : 0)));
}

function phases(events: GameEvent[]) {
  const has = (ranged: boolean) =>
    events.some((e) => (e.type === 'damaged' || e.type === 'missed') && e.ranged === ranged);
  const ranged = has(true) ? PHASE.ranged : 0;
  const moving = moveSteps(events) * PHASE.step;
  return { ranged, moving, melee: has(false) ? PHASE.melee : 0 };
}

function duration(events: GameEvent[]) {
  const p = phases(events);
  return p.ranged + p.moving + p.melee;
}

type Ctx = CanvasRenderingContext2D;

function hexPath(ctx: Ctx, [x, y]: [number, number], r = 1) {
  ctx.beginPath();
  for (let i = 0; i < 6; i++) {
    const a = (Math.PI / 3) * i - Math.PI / 2;
    ctx.lineTo(x + r * Math.cos(a), y + r * Math.sin(a));
  }
  ctx.closePath();
}

function paint(ctx: Ctx, scene: Scene, size: { w: number; h: number }, play: (Playback & { clock: number }) | null) {
  const { map } = scene;
  // 播放時地面資訊維持結算前的樣子，播完才更新。
  const state = play ? play.before : scene.state;
  const cells: Cell[] = map.terrain.map((_, i) => [i % map.width, Math.floor(i / map.width)]);
  const terrain = ([c, r]: Cell) => map.terrain[r * map.width + c];
  const works = new Map(state?.works.map((w) => [key(w.at), w]));

  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  // 紙張
  ctx.fillStyle = 'rgba(0,0,0,.35)';
  ctx.fillRect(-0.15, -0.1, size.w + 0.5, size.h + 0.5);
  ctx.fillStyle = '#e4d9b6';
  ctx.fillRect(-0.25, -0.25, size.w + 0.5, size.h + 0.5);

  for (const at of cells) {
    hexPath(ctx, center(at), 1.01);
    ctx.fillStyle = COLOR[terrain(at)!];
    ctx.fill();
  }
  for (const at of cells) decorate(ctx, map, at, terrain, works.get(key(at))?.bridge ?? false);
  ctx.strokeStyle = 'rgba(59,52,36,.22)';
  ctx.lineWidth = 0.03;
  for (const at of cells) {
    hexPath(ctx, center(at));
    ctx.stroke();
  }

  for (const w of works.values()) if (w.fort > 0) drawFort(ctx, center(w.at), w.fort);

  const owners = new Map(state?.cities.map((c) => [key(c.at), c.owner]));
  for (const at of cells) {
    if (terrain(at) !== 'city') continue;
    const hq = map.hq.findIndex((h) => key(h) === key(at));
    const owner = state ? owners.get(key(at)) : hq === 0 ? 'red' : hq === 1 ? 'blue' : null;
    drawCity(ctx, center(at), owner ?? null, hq >= 0);
  }

  for (const o of scene.overlays) for (const at of o.cells) drawOverlay(ctx, center(at), o.side);
  if (state) {
    const seen = new Set(state.visible.map(key));
    for (const at of cells) {
      if (seen.has(key(at))) continue;
      hexPath(ctx, center(at), 1.01);
      ctx.fillStyle = 'rgba(38,42,36,.46)';
      ctx.fill();
    }
  } else {
    ctx.strokeStyle = SIDE_COLOR.red;
    ctx.lineWidth = 0.07;
    for (const at of map.zone) {
      hexPath(ctx, center(at), 0.86);
      ctx.stroke();
    }
  }

  if (!play) {
    for (const r of scene.reach) {
      const [x, y] = center(r.at);
      hexPath(ctx, [x, y], 0.9);
      ctx.fillStyle = r.crowded ? 'rgba(255,255,255,.18)' : 'rgba(255,255,255,.42)';
      ctx.fill();
      // 要穿過友軍才到得了的格子用虛線框。
      ctx.strokeStyle = 'rgba(40,33,18,.8)';
      ctx.lineWidth = 0.05;
      ctx.setLineDash(r.crowded ? [0.14, 0.14] : []);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    for (const at of scene.targets) {
      hexPath(ctx, center(at), 0.86);
      ctx.strokeStyle = '#8c1d14';
      ctx.lineWidth = 0.12;
      ctx.stroke();
    }
    if (state) for (const u of state.units) drawOrder(ctx, u, scene.orders.get(u.id));
  }

  if (!state) {
    scene.force.forEach((p, i) => drawUnit(ctx, center(p.at), 'red', p.kind, i, 1, 0, scene.selected === i));
    return;
  }
  const { maxHp } = scene;
  const spots = play ? positions(play) : null;
  const paintUnit = (u: Unit | Enemy, side: 'red' | 'blue') => {
    const spot = spots?.get(`${side}${u.id}`);
    if (spot === null) return;
    const cut = u.cut ?? 0;
    const picked = !play && side === 'red' && scene.selected === u.id;
    drawUnit(ctx, spot ?? center(u.at), side, u.kind, u.id, u.hp / maxHp[u.kind], cut, picked);
  };
  const shown = (side: Side, units: (Unit | Enemy)[]) => (play ? withArrivals(play, side, units, maxHp) : units);
  shown('blue', state.enemies).forEach((u) => paintUnit(u, 'blue'));
  shown('red', state.units).forEach((u) => paintUnit(u, 'red'));
  if (play) drawStrikes(ctx, play);
}

/** 加上結算前看不到、但移動途中進入視野的單位。 */
function withArrivals(play: Playback, side: Side, units: (Unit | Enemy)[], maxHp: Record<Kind, number>) {
  const known = new Set(units.map((e) => e.id));
  const arrivals = play.events.flatMap((e): Enemy[] => {
    if (e.type !== 'moved' || e.unit.side !== side || known.has(e.unit.id)) return [];
    const at = e.steps.find((s) => s !== null);
    return at ? [{ id: e.unit.id, kind: e.unit.kind, hp: maxHp[e.unit.kind], at }] : [];
  });
  return [...units, ...arrivals];
}

/** 每個移動中單位目前的位置；`null` 表示此刻不在視野內。 */
function positions(play: Playback & { clock: number }) {
  const p = phases(play.events);
  const t = Math.max(0, play.clock - p.ranged) / PHASE.step;
  const spots = new Map<string, [number, number] | null>();
  for (const e of play.events) {
    if (e.type !== 'moved') continue;
    const last = e.steps.length - 1;
    const i = Math.min(Math.floor(t), last);
    const from = e.steps[i] ?? null;
    const to = e.steps[Math.min(i + 1, last)] ?? null;
    const f = i >= last ? 0 : t - i;
    let spot: [number, number] | null = null;
    if (from && to) {
      const [a, b] = [center(from), center(to)];
      spot = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
    } else if (from && f < 0.5) spot = center(from);
    else if (to && f >= 0.5) spot = center(to);
    spots.set(`${e.unit.side}${e.unit.id}`, spot);
  }
  // 遠程攻擊先殲滅的單位，不會在移動階段繼續顯示。
  const early = new Set(play.events.flatMap((e) => (e.type === 'damaged' && e.ranged ? [`${e.target.side}${e.target.id}`] : [])));
  const melee = new Set(play.events.flatMap((e) => (e.type === 'damaged' && !e.ranged ? [`${e.target.side}${e.target.id}`] : [])));
  for (const e of play.events) {
    if (e.type !== 'destroyed') continue;
    const id = `${e.unit.side}${e.unit.id}`;
    if (early.has(id) && !melee.has(id) && play.clock > p.ranged) spots.set(id, null);
  }
  return spots;
}

function drawStrikes(ctx: Ctx, play: Playback & { clock: number }) {
  const p = phases(play.events);
  for (const e of play.events) {
    if (e.type !== 'damaged' && e.type !== 'missed') continue;
    const start = e.ranged ? 0 : p.ranged + p.moving;
    const f = (play.clock - start) / (e.ranged ? PHASE.ranged : PHASE.melee);
    if (f < 0 || f >= 1) continue;
    const to = center(e.at);
    if (e.from) {
      const from = center(e.from);
      const head = Math.min(1, f * 2);
      ctx.strokeStyle = 'rgba(30,24,14,.75)';
      ctx.lineWidth = 0.12;
      ctx.setLineDash(e.ranged ? [0.18, 0.2] : []);
      ctx.beginPath();
      ctx.moveTo(...from);
      ctx.lineTo(from[0] + (to[0] - from[0]) * head, from[1] + (to[1] - from[1]) * head);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    if (f < 0.35) continue;
    ctx.font = '900 .85px "Noto Sans TC", "PingFang TC", sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineWidth = 0.2;
    ctx.strokeStyle = '#fff8e2';
    ctx.fillStyle = '#7d150d';
    const label = e.type === 'damaged' ? `−${e.amount}` : '落空';
    const y = to[1] - 0.7 - f * 0.6;
    ctx.strokeText(label, to[0], y);
    ctx.fillText(label, to[0], y);
  }
}

function decorate(ctx: Ctx, map: MapInfo, at: Cell, terrain: (c: Cell) => Terrain | undefined, bridge: boolean) {
  const [x, y] = center(at);
  const here = terrain(at);
  const near = neighbors(at).filter(([c, r]) => c >= 0 && r >= 0 && c < map.width && r < map.height);
  ctx.strokeStyle = INK;
  if (here === 'forest') {
    ctx.fillStyle = '#6f7f4c';
    for (const [dx, dy] of [[-0.42, 0.12], [0.02, -0.3], [0.44, 0.16], [0, 0.42]] as const) {
      ctx.beginPath();
      ctx.arc(x + dx, y + dy, 0.2, 0, 7);
      ctx.fill();
    }
  } else if (here === 'mountain') {
    // 等高線
    ctx.strokeStyle = 'rgba(96,62,28,.75)';
    ctx.lineWidth = 0.045;
    const wobble = ((at[0] * 7 + at[1] * 13) % 5) / 10;
    for (const r of [0.74, 0.5, 0.25]) {
      ctx.beginPath();
      ctx.ellipse(x + (0.74 - r) * 0.25, y - (0.74 - r) * 0.2, r, r * (0.7 + wobble * 0.3), wobble, 0, 7);
      ctx.stroke();
    }
  } else if (here === 'river') {
    ctx.strokeStyle = 'rgba(245,250,245,.6)';
    ctx.lineWidth = 0.05;
    for (const dy of [-0.3, 0.05, 0.4]) {
      ctx.beginPath();
      ctx.moveTo(x - 0.45, y + dy);
      ctx.quadraticCurveTo(x - 0.2, y + dy - 0.18, x, y + dy);
      ctx.quadraticCurveTo(x + 0.2, y + dy + 0.18, x + 0.45, y + dy);
      ctx.stroke();
    }
    if (bridge) {
      ctx.fillStyle = '#7a5c36';
      ctx.fillRect(x - 0.8, y - 0.24, 1.6, 0.48);
      ctx.strokeStyle = '#e8d9b0';
      ctx.lineWidth = 0.05;
      for (let i = -3; i <= 3; i++) {
        ctx.beginPath();
        ctx.moveTo(x + i * 0.22, y - 0.24);
        ctx.lineTo(x + i * 0.22, y + 0.24);
        ctx.stroke();
      }
    }
  }
  if (here === 'road' || here === 'city') {
    for (const [width, color] of [[0.26, '#7c6843'], [0.15, '#f3ead0']] as const) {
      ctx.strokeStyle = color;
      ctx.lineWidth = width;
      for (const n of near) {
        const t = terrain(n);
        if (t !== 'road' && !(t === 'city' && here === 'road')) continue;
        const [nx, ny] = center(n);
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo((x + nx) / 2, (y + ny) / 2);
        ctx.stroke();
      }
    }
  }
}

export function neighbors([c, r]: Cell): Cell[] {
  const s = r & 1;
  return [[c - 1, r], [c + 1, r], [c - 1 + s, r - 1], [c + s, r - 1], [c - 1 + s, r + 1], [c + s, r + 1]];
}

/** 淡色加斜線：紅方往右上，藍方往右下，重疊時變成交叉線，不只靠顏色分辨。 */
function drawOverlay(ctx: Ctx, [x, y]: [number, number], side: Side) {
  hexPath(ctx, [x, y]);
  ctx.fillStyle = side === 'red' ? 'rgba(169,47,36,.16)' : 'rgba(34,84,138,.18)';
  ctx.fill();
  const lean = side === 'red' ? -0.36 : 0.36;
  ctx.strokeStyle = SIDE_COLOR[side];
  ctx.lineWidth = 0.06;
  ctx.beginPath();
  for (const dx of [-0.42, 0, 0.42]) {
    ctx.moveTo(x + dx - 0.36, y - lean);
    ctx.lineTo(x + dx + 0.36, y + lean);
  }
  ctx.stroke();
}

function drawFort(ctx: Ctx, [x, y]: [number, number], level: number) {
  ctx.strokeStyle = '#4b3a1c';
  for (let i = 0; i < level; i++) {
    ctx.lineWidth = 0.09;
    ctx.setLineDash([0.2, 0.12]);
    hexPath(ctx, [x, y], 0.92 - i * 0.13);
    ctx.stroke();
  }
  ctx.setLineDash([]);
}

function drawCity(ctx: Ctx, [x, y]: [number, number], owner: 'red' | 'blue' | null, hq: boolean) {
  ctx.fillStyle = owner ? SIDE_COLOR[owner] : '#6e6552';
  ctx.strokeStyle = '#f3ead0';
  ctx.lineWidth = 0.05;
  // 城市在格子上緣，棋子放上去仍看得到。
  for (const [dx, w, h] of [[-0.4, 0.28, 0.3], [-0.12, 0.28, 0.5], [0.16, 0.28, 0.36]] as const) {
    ctx.beginPath();
    ctx.rect(x + dx, y - 0.25 - h, w, h);
    ctx.fill();
    ctx.stroke();
  }
  if (hq) {
    ctx.strokeStyle = owner ? SIDE_COLOR[owner] : '#6e6552';
    ctx.lineWidth = 0.13;
    hexPath(ctx, [x, y], 0.9);
    ctx.stroke();
  }
}

function drawOrder(ctx: Ctx, u: Unit, order: Command | undefined) {
  if (!order || order.type === 'hold') return;
  const from = center(u.at);
  if (order.type === 'fortify') {
    ctx.strokeStyle = '#fffdf2';
    ctx.lineWidth = 0.12;
    hexPath(ctx, from, 0.96);
    ctx.stroke();
    return;
  }
  const path = order.type === 'move' ? order.path : [order.at];
  const color = order.type === 'attack' ? '#8c1d14' : order.type === 'build_bridge' ? '#5c4322' : '#fffdf2';
  const end = center(path[path.length - 1]!);
  const before = path.length > 1 ? center(path[path.length - 2]!) : from;
  for (const [width, stroke] of [[0.26, 'rgba(30,24,14,.55)'], [0.14, color]] as const) {
    ctx.strokeStyle = stroke;
    ctx.fillStyle = stroke;
    ctx.lineWidth = width;
    ctx.beginPath();
    ctx.moveTo(...from);
    for (const p of path) ctx.lineTo(...center(p));
    ctx.stroke();
    const a = Math.atan2(end[1] - before[1], end[0] - before[0]);
    ctx.beginPath();
    for (const turn of [2.5, 0, -2.5]) {
      const reach = turn ? 0.42 : 0.12;
      ctx.lineTo(end[0] + Math.cos(a + turn) * reach, end[1] + Math.sin(a + turn) * reach);
    }
    ctx.stroke();
  }
}

/** 紅方是方形棋子、藍方是圓形棋子，不只靠顏色分辨。 */
function drawUnit(ctx: Ctx, [x, y]: [number, number], side: 'red' | 'blue', kind: Kind, id: number, health: number, cut: number, picked: boolean) {
  const shape = (r: number) => {
    ctx.beginPath();
    if (side === 'red') ctx.roundRect(x - r, y - r, r * 2, r * 2, 0.12);
    else ctx.arc(x, y, r * 1.1, 0, 7);
  };
  ctx.fillStyle = 'rgba(20,16,8,.4)';
  ctx.save();
  ctx.translate(0.07, 0.1);
  shape(0.58);
  ctx.fill();
  ctx.restore();
  if (picked) {
    shape(0.74);
    ctx.fillStyle = '#fffdf2';
    ctx.fill();
  }
  shape(0.58);
  ctx.fillStyle = SIDE_COLOR[side];
  ctx.fill();
  ctx.strokeStyle = '#f6eed6';
  ctx.lineWidth = 0.06;
  ctx.stroke();
  ctx.fillStyle = '#fffaf0';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.font = '700 .68px "Noto Sans TC", "PingFang TC", "Microsoft JhengHei", sans-serif';
  ctx.fillText(KIND[kind].mark, x - 0.06, y - 0.08);
  ctx.font = '700 .3px system-ui, sans-serif';
  ctx.fillText(String(id + 1), x + 0.41, y - 0.3);
  // 生命
  ctx.fillStyle = 'rgba(0,0,0,.45)';
  ctx.fillRect(x - 0.42, y + 0.33, 0.84, 0.13);
  ctx.fillStyle = '#f6eed6';
  ctx.fillRect(x - 0.42, y + 0.33, 0.84 * Math.max(0, Math.min(1, health)), 0.13);
  if (cut > 0) {
    ctx.beginPath();
    ctx.arc(x - 0.52, y - 0.52, 0.27, 0, 7);
    ctx.fillStyle = '#1f1b12';
    ctx.fill();
    ctx.fillStyle = '#fffaf0';
    ctx.font = '700 .32px "Noto Sans TC", sans-serif';
    ctx.fillText('斷', x - 0.52, y - 0.51);
  }
}
