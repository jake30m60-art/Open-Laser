import { defineConfig, mergeConfig } from 'vitest/config';
import app from './vite.config';

// Tests get style sheets empty; the one with the icons is looked into.
export default mergeConfig(app, defineConfig({ test: { css: { include: [/app\.css/] } } }));
