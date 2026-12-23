import React from 'react';

export default {
  title: 'Demo/Button',
  parameters: { layout: 'fullscreen' },
  render: () => <div style={{ width: '100vw', height: '100vh', background: 'red' }} />,
};

let attempts = 0;
export const Primary = {
  parameters: {
    testudo: {
      compareToPrevious: true,
      // The smoke test's project mapping must win over this story path.
      ...(import.meta.env.VITE_CONFLICT && { reference: 'unused.png' }),
      viewport: { width: 320, height: 80 },
    },
  },
  async play({ canvasElement }) {
    await new Promise(resolve => setTimeout(resolve, 80));
    const change = import.meta.env.VITE_CHANGE;
    const block = canvasElement.firstChild;
    block.style.background = change === 'yes' ? 'linear-gradient(to right, blue 50%, red 50%)' : 'blue';
    if (change === 'retry' && attempts++ === 0) block.style.background = 'red';
    if (change === 'assert') throw Error('Original play assertion');
    if (change === 'recover' && attempts++ === 0) {
      const img = new Image();
      img.src = 'data:image/png;base64,AAAA';
      block.append(img);
    }
    if (change === 'unstable') {
      let frame = 0;
      function animate() {
        if (!block.isConnected) return;
        block.style.background = `rgb(${frame++ % 256},0,0)`;
        requestAnimationFrame(animate);
      }
      animate();
    }
  },
};

export const Unconfigured = {};
