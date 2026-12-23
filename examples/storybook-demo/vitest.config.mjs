import { storybookTest } from '@storybook/addon-vitest/vitest-plugin';
import { playwright } from '@vitest/browser-playwright';

export default {
  // The smoke test runs in an isolated child project with shared dependencies.
  server: { fs: { allow: ['.', '../node_modules'] } },
  plugins: [storybookTest()],
  test: {
    browser: {
      enabled: true, headless: true, provider: playwright(),
      instances: [{ browser: 'chromium' }],
    },
  },
};
