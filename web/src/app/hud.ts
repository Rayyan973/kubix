export interface Hud {
    setMoveCount(count: number): void;
    setSeed(seed: number | null): void;
    setStatus(text: string): void;
    readonly resetButton: HTMLButtonElement;
    readonly scrambleButton: HTMLButtonElement;
    readonly solveButton: HTMLButtonElement;
}

function button(label: string): HTMLButtonElement {
    const el = document.createElement('button');
    el.textContent = label;
    el.style.cssText =
        'background:#00000066;color:inherit;border:1px solid #ffffff33;border-radius:6px;' +
        'padding:4px 10px;font:inherit;cursor:pointer;pointer-events:auto;';
    return el;
}

/** A minimal move counter, seed display, scramble/solve/reset buttons, and a status line. */
export function createHud(root: HTMLElement): Hud {
    const container = document.createElement('div');
    container.style.cssText =
        'position:fixed;top:12px;left:12px;right:12px;pointer-events:none;display:flex;flex-direction:column;gap:8px;' +
        'font:14px system-ui,sans-serif;color:#e8e8ec;user-select:none;';

    const row = document.createElement('div');
    row.style.cssText = 'display:flex;flex-wrap:wrap;gap:10px;align-items:center;';

    const counter = document.createElement('span');
    counter.textContent = 'Moves: 0';
    counter.style.cssText = 'background:#00000066;padding:4px 10px;border-radius:6px;';

    const seedLabel = document.createElement('span');
    seedLabel.textContent = 'Seed: —';
    seedLabel.style.cssText = 'background:#00000066;padding:4px 10px;border-radius:6px;';

    const scrambleButton = button('Scramble');
    const solveButton = button('Solve');
    const resetButton = button('Reset');

    row.append(counter, seedLabel, scrambleButton, solveButton, resetButton);

    const status = document.createElement('span');
    status.setAttribute('role', 'status');
    status.style.cssText =
        'background:#00000066;padding:4px 10px;border-radius:6px;display:none;align-self:flex-start;max-width:60ch;';

    container.append(row, status);
    root.appendChild(container);

    return {
        setMoveCount: (count) => {
            counter.textContent = `Moves: ${count}`;
        },
        setSeed: (seed) => {
            seedLabel.textContent = `Seed: ${seed ?? '—'}`;
        },
        setStatus: (text) => {
            status.textContent = text;
            status.style.display = text ? 'block' : 'none';
        },
        resetButton,
        scrambleButton,
        solveButton,
    };
}
