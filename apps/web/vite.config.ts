import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  base: './',
  plugins: [react()],
  assetsInclude: ['**/*.cwr'],
  // 引擎與地圖都在 repo 根目錄。
  server: { fs: { allow: ['../..'] } },
});
