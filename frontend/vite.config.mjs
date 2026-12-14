import { defineConfig, transformWithEsbuild } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [
    {
      name: 'jsx-in-js',
      enforce: 'pre',
      transform(source, id) {
        if (/\/src\/.*\.js$/.test(id)) {
          return transformWithEsbuild(source, id, { loader: 'jsx', jsx: 'automatic' });
        }
      },
    },
    react(),
  ],
  define: { 'process.env.REACT_APP_API_URL': JSON.stringify(process.env.REACT_APP_API_URL || '') },
  optimizeDeps: { esbuildOptions: { loader: { '.js': 'jsx' } } },
  server: {
    host: process.env.HOST || '127.0.0.1',
    port: Number(process.env.PORT || 3000),
    strictPort: true,
    proxy: {
      '/api': {
        target: process.env.API_PROXY_TARGET || process.env.REACT_APP_API_URL || 'http://localhost:8080',
        changeOrigin: true,
      },
    },
  },
  build: { outDir: 'build', assetsDir: 'static', sourcemap: false },
  test: { globals: true, environment: 'jsdom', include: ['src/**/*.{test,spec}.{js,jsx,ts,tsx}'] },
});
