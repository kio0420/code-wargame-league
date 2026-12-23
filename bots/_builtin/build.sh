#!/bin/sh
# 重新編譯五個內建對手。修改策略、規則或 ABI 後執行，並提交 wasm/ 的變更。
set -eu
cd "$(dirname "$0")/../.."
bots="recruit charge turtle raider staff"
cargo build --locked -p builtin-bots --profile web --target wasm32-unknown-unknown \
    $(for b in $bots; do printf -- '--example %s ' "$b"; done)
mkdir -p bots/_builtin/wasm
for b in $bots; do
    install -m 644 "target/wasm32-unknown-unknown/web/examples/$b.wasm" bots/_builtin/wasm/
done
ls -l bots/_builtin/wasm
