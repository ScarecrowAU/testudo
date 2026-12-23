import React from 'react';

export default {
  title: 'Demo/Icon',
  parameters: { layout: 'fullscreen' },
  render: () => <div style={{ width: '100vw', height: '100vh', background: 'green' }} />,
};

export const Primary = {
  parameters: {
    testudo: {
      compareToPrevious: true,
      viewport: { width: 320, height: 80 },
      ...(import.meta.env.VITE_REFERENCE && {
        reference: 'green.png',
        comparison: { design: { ignoreAntialiasing: true, colourThreshold: 0.02 } },
      }),
    },
  },
};
