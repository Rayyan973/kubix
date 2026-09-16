export interface Hud {
  setMoveCount(count: number): void;
  setSeed(seed: number): void;
  readonly resetButton: HTMLButtonElement;
  readonly scrambleButton: HTMLButtonElement;
}

function button(label: string): HTMLButtonElement {
  const el = document.createElement('button');
  el.textContent = label;
  el.style.cssText =
    'background:#00000066;color:inherit;border:1px solid #ffffff33;border-radius:6px;' +
    'padding:4px 10px;font:inherit;cursor:pointer;';
  return el;
}

/** A minimal move counter, seed display, scramble and reset buttons overlaid on the canvas. */
export function createHud(root: HTMLElement): Hud {
  const container = document.createElement('div');
  container.style.cssText =
    'position:fixed;top:12px;left:12px;display:flex;gap:10px;align-items:center;' +
    'font:14px system-ui,sans-serif;color:#e8e8ec;user-select:none;';

  const counter = document.createElement('span');
  counter.textContent = 'Moves: 0';
  counter.style.cssText = 'background:#00000066;padding:4px 10px;border-radius:6px;';

  const seedLabel = document.createElement('span');
  seedLabel.textContent = 'Seed: —';
  seedLabel.style.cssText = 'background:#00000066;padding:4px 10px;border-radius:6px;';

  const scrambleButton = button('Scramble');
  const resetButton = button('Reset');

  container.append(counter, seedLabel, scrambleButton, resetButton);
  root.appendChild(container);

  return {
    setMoveCount: (count) => {
      counter.textContent = `Moves: ${count}`;
    },
    setSeed: (seed) => {
      seedLabel.textContent = `Seed: ${seed}`;
    },
    resetButton,
    scrambleButton,
  };
}
