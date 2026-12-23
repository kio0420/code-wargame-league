import { useEffect, useRef } from 'react';
import type { Rules, Terrain } from './engine';
import { KIND, TERRAIN } from './text';

const SHOWN: Terrain[] = ['plain', 'road', 'forest', 'mountain', 'city'];

export function Help({ rules, onClose }: { rules: Rules; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog ref={dialog} onClose={onClose} aria-labelledby="help-title">
      <div className="help-head">
        <h2 id="help-title">規則</h2>
        <button type="button" onClick={() => dialog.current?.close()}>關閉</button>
      </div>
      <h3>怎麼贏</h3>
      <p>
        連續 {rules.hq_hold} 個回合結束時都有單位站在藍軍總部上，就立刻獲勝。否則打滿 {rules.max_turns} 回合比分數：每座城市每回合 {rules.city_points} 分，殲滅敵軍得到它的花費。
      </p>
      <h3>每回合的順序</h3>
      <ol>
        <li>砲兵開火，移動也躲不掉</li>
        <li>雙方同時移動，敵我搶同一格就都進不去</li>
        <li>近戰，打的是格子，敵軍走開就落空</li>
        <li>工事和橋完工</li>
        <li>檢查補給</li>
        <li>計算城市與分數</li>
      </ol>
      <p>待命的單位被打不會還手。友軍停著時，不能從他們身上穿過去。</p>
      <h3>補給</h3>
      <p>
        單位要能連到己方控制的城市，沿道路最遠 20 格，走平原 10 格。敵軍站在路線上就會擋住。斷補給滿 {rules.weakened_after} 回合後，攻擊降為 {rules.weakened_attack}%；第 {rules.starve_after} 回合起，每回合損失 {rules.starve_percent}% 生命。
      </p>
      <h3>兵種</h3>
      <div className="scroll">
        <table>
          <thead>
            <tr><th>兵種</th><th>生命</th><th>攻擊</th><th>防禦</th><th>移動</th><th>視野</th><th>射程</th><th>花費</th></tr>
          </thead>
          <tbody>
            {rules.kinds.map((k) => (
              <tr key={k.kind}>
                <th>{KIND[k.kind].name}</th>
                <td>{k.hp}</td><td>{k.attack}</td><td>{k.defense}</td><td>{k.movement}</td>
                <td>{k.sight}</td><td>{k.range}</td><td>{k.cost}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <h3>地形：移動成本與防禦</h3>
      <div className="scroll">
        <table>
          <thead>
            <tr><th>兵種（每回合點數）</th>{SHOWN.map((t) => <th key={t}>{TERRAIN[t]}</th>)}</tr>
          </thead>
          <tbody>
            {rules.kinds.map((k) => (
              <tr key={k.kind}>
                <th>{KIND[k.kind].name}（{k.points}）</th>
                {SHOWN.map((t) => <td key={t}>{k.move_cost[t]}，{k.guard[t]}%</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p>河流要架橋才能過。站在橋上防禦只剩 80%。工事 1 級防禦 125%，2 級 150%，會一直留在格子上。</p>
    </dialog>
  );
}
