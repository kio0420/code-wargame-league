import code from './bot-worker.js?raw';
import { fromHex, toHex } from './hex-text';

/** 由弱到強。 */
export const BUILTIN = [
  { id: 'recruit', name: '新兵', note: '隨機亂走' },
  { id: 'charge', name: '衝鋒', note: '全軍直取總部' },
  { id: 'raider', name: '斷糧', note: '奪城並切斷補給' },
  { id: 'turtle', name: '烏龜', note: '固守總部與附近城市' },
  { id: 'staff', name: '參謀', note: '最強，會評估每一步' },
];

const urls = import.meta.glob<string>('../../../bots/_builtin/wasm/*.wasm', {
  query: '?url',
  import: 'default',
  eager: true,
});

export const MAX_WASM_BYTES = 1024 * 1024;
/** 瀏覽器無法計算運算量，只能限制時間。正式環境一回合約 20 毫秒就到上限。 */
const LOAD_MS = 15_000;
const INIT_MS = 5_000;
const TURN_MS = 2_000;

/** 從電腦開啟的指揮官。只留在記憶體，不會上傳。 */
const local = new Map<string, Uint8Array>();
export const LOCAL = 'local:';
export function addLocal(name: string, bytes: Uint8Array): string {
  const id = LOCAL + name;
  local.set(id, bytes);
  return id;
}
export const isLocal = (id: string) => id.startsWith(LOCAL);
export const botName = (id: string) => BUILTIN.find((b) => b.id === id)?.name ?? id.slice(LOCAL.length);

async function wasm(id: string): Promise<Uint8Array> {
  const mine = local.get(id);
  if (mine) return mine;
  if (!BUILTIN.some((b) => b.id === id)) throw new Error('請重新選擇 bot.wasm。');
  const embedded = (globalThis as { __BOTS__?: Record<string, string> }).__BOTS__?.[id];
  if (embedded) return Uint8Array.from(atob(embedded), (c) => c.charCodeAt(0));
  const reply = await fetch(urls[`../../../bots/_builtin/wasm/${id}.wasm`]!).catch(() => null);
  if (!reply?.ok) throw new Error('無法下載內建對手，請檢查網路後再試。');
  return new Uint8Array(await reply.arrayBuffer());
}

/** 一支執行中的指揮官。輸入與輸出都是十六進位文字。 */
export class Bot {
  private fail: ((e: Error) => void) | null = null;
  private constructor(private readonly worker: Worker, readonly label: string) {}

  static async load(id: string, label: string): Promise<Bot> {
    const bytes = await wasm(id);
    const url = URL.createObjectURL(new Blob([code], { type: 'text/javascript' }));
    const bot = new Bot(new Worker(url), label);
    try {
      await bot.ask({ wasm: bytes }, LOAD_MS);
      return bot;
    } catch (e) {
      bot.close();
      throw e;
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  init = (input: string) => this.run('init', input, INIT_MS);
  turn = (input: string) => this.run('turn', input, TURN_MS);

  close() {
    this.worker.terminate();
    this.fail?.(new Error('對戰已經取消。'));
  }

  private async run(name: string, input: string, limit: number): Promise<string> {
    return toHex((await this.ask({ name, input: fromHex(input) }, limit))!);
  }

  private ask(message: object, limit: number): Promise<Uint8Array | undefined> {
    return new Promise((resolve, reject) => {
      const done = () => {
        clearTimeout(timer);
        this.fail = null;
      };
      const stop = (why: string) => this.fail?.(new Error(`${this.label}的程式${why}。`));
      this.fail = (e) => {
        done();
        reject(e);
      };
      const timer = setTimeout(() => {
        this.worker.terminate();
        stop(`超過 ${limit / 1000} 秒沒有回應`);
      }, limit);
      this.worker.onmessage = ({ data }: MessageEvent<{ output?: Uint8Array; error?: string }>) => {
        if (data.error !== undefined) return stop(`失敗：${data.error}`);
        done();
        resolve(data.output);
      };
      this.worker.onerror = () => stop('無法執行');
      this.worker.postMessage(message);
    });
  }
}
