import { beforeEach } from 'vitest';
import { commands, page } from 'vitest/browser';

// addon-vitest assigns the composed story to the Vitest context immediately
// before applying its viewport and calling run(). Wrap just that invocation.
beforeEach((context) => {
  // Vitest reuses its context on retry; re-arm the setter on every attempt.
  if (!Object.getOwnPropertyDescriptor(context, 'story')?.configurable && 'story' in context) return;
  Object.defineProperty(context, 'story', {
    configurable: true,
    set(story) {
      Object.defineProperty(context, 'story', { value: story, writable: true, configurable: true });
      if (typeof story?.run !== 'function') return;
      const run = story.run;
      story.run = async function (...args) {
        const { task } = context;
        const info = { story: task.meta.storyId || story.id, test: task.id, options: story.parameters.testudo };
        const config = await commands.testudoPrepare(info);
        if (!config) return run.apply(this, args);
        if (config.width) await page.viewport(config.width, config.height);
        let result;
        try {
          result = await run.apply(this, args);
        } catch (error) {
          // Keep the original play/assertion failure even if capture also fails.
          await commands.testudoCapture(info).catch(() => {});
          throw error;
        }
        await commands.testudoCapture(info);
        return result;
      };
    },
  });
});
