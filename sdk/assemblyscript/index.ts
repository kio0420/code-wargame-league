/**
 * 用 AssemblyScript 寫指揮官的 SDK。說明見 `sdk/README.md`。
 *
 * 1. 繼承 Commander，實作 deploy 與 turn。
 * 2. 呼叫 register，並匯出 alloc、init、turn。
 */
export * from "./src/rules";
export * from "./src/map";
export * from "./src/paths";
export * from "./src/state";
export * from "./src/field";
export { Commander, register, alloc, init, turn } from "./src/commander";
