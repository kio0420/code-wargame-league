import crossing from '../../../maps/crossing.txt?raw';
import valley from '../../../maps/valley.txt?raw';

export const MAPS = [
  { id: 'valley', name: '河谷', size: '16 × 12', text: valley },
  { id: 'crossing', name: '渡口', size: '32 × 24', text: crossing },
];
export const mapText = (id: string) => (MAPS.find((m) => m.id === id) ?? MAPS[0]!).text;
export const mapName = (id: string) => MAPS.find((m) => m.id === id)?.name ?? id;
