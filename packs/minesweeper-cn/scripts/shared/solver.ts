export interface CellPos {
  r: number;
  c: number;
}

export interface SolveDecision {
  safeClicks: CellPos[];
  mineFlags: CellPos[];
  guess: CellPos | null;
}

/**
 * Cell state encoding:
 * -2 = unrevealed unknown
 * -1 = flagged mine
 * 0..8 = revealed number
 */
export function solveBoard(
  board: number[][],
  rows: number,
  cols: number,
  totalMines: number
): SolveDecision {
  const safeSet = new Set<string>();
  const mineSet = new Set<string>();
  const key = (r: number, c: number) => `${r},${c}`;

  const neighbors = (r: number, c: number): CellPos[] => {
    const out: CellPos[] = [];
    for (let dr = -1; dr <= 1; dr++) {
      for (let dc = -1; dc <= 1; dc++) {
        if (dr === 0 && dc === 0) continue;
        const nr = r + dr;
        const nc = c + dc;
        if (nr >= 0 && nr < rows && nc >= 0 && nc < cols) {
          out.push({ r: nr, c: nc });
        }
      }
    }
    return out;
  };

  interface Constraint {
    r: number;
    c: number;
    remaining: number;
    unknowns: string[];
  }

  const constraints: Constraint[] = [];
  let flaggedTotal = 0;
  const allUnknowns: CellPos[] = [];

  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const v = board[r][c];
      if (v === -1) flaggedTotal++;
      if (v === -2) allUnknowns.push({ r, c });
      if (v >= 1 && v <= 8) {
        const nbs = neighbors(r, c);
        let flags = 0;
        const unks: string[] = [];
        for (const n of nbs) {
          const nv = board[n.r][n.c];
          if (nv === -1) flags++;
          else if (nv === -2) unks.push(key(n.r, n.c));
        }
        if (unks.length > 0) {
          const rem = v - flags;
          if (rem === 0) {
            for (const u of unks) safeSet.add(u);
          } else if (rem === unks.length) {
            for (const u of unks) mineSet.add(u);
          } else if (rem > 0) {
            constraints.push({ r, c, remaining: rem, unknowns: unks });
          }
        }
      }
    }
  }

  // Pass 2: coupled subset constraint deduction
  if (safeSet.size === 0 && mineSet.size === 0 && constraints.length > 1) {
    for (let i = 0; i < constraints.length; i++) {
      const a = constraints[i];
      const setA = new Set(a.unknowns);
      for (let j = 0; j < constraints.length; j++) {
        if (i === j) continue;
        const b = constraints[j];
        if (a.unknowns.length >= b.unknowns.length) continue;
        if (Math.abs(a.r - b.r) > 2 || Math.abs(a.c - b.c) > 2) continue;

        let isSubset = true;
        for (const u of a.unknowns) {
          if (!b.unknowns.includes(u)) {
            isSubset = false;
            break;
          }
        }
        if (!isSubset) continue;

        const diff = b.unknowns.filter((u) => !setA.has(u));
        const dm = b.remaining - a.remaining;
        if (dm === 0) {
          for (const u of diff) safeSet.add(u);
        } else if (dm === diff.length) {
          for (const u of diff) mineSet.add(u);
        }
      }
    }
  }

  const parseKey = (k: string): CellPos => {
    const [rs, cs] = k.split(",");
    return { r: Number(rs), c: Number(cs) };
  };

  const safeClicks = Array.from(safeSet).map(parseKey);
  const mineFlags = Array.from(mineSet).map(parseKey);

  if (safeClicks.length > 0 || mineFlags.length > 0) {
    return { safeClicks, mineFlags, guess: null };
  }

  // Pass 3: probability-based safest guess
  if (allUnknowns.length === 0) {
    return { safeClicks: [], mineFlags: [], guess: null };
  }

  // Opening move: click center
  if (allUnknowns.length === rows * cols) {
    return {
      safeClicks: [],
      mineFlags: [],
      guess: { r: Math.floor(rows / 2), c: Math.floor(cols / 2) },
    };
  }

  const remainingMines = Math.max(1, totalMines - flaggedTotal);
  const globalProb = remainingMines / allUnknowns.length;

  // Track highest local mine probability for each frontier cell
  const riskMap = new Map<string, number>();
  for (const con of constraints) {
    const p = con.remaining / con.unknowns.length;
    for (const u of con.unknowns) {
      const prev = riskMap.get(u) ?? 0;
      if (p > prev) riskMap.set(u, p);
    }
  }

  let best: CellPos = allUnknowns[0];
  let bestRisk = 2.0;
  for (const cell of allUnknowns) {
    const k = key(cell.r, cell.c);
    const risk = riskMap.has(k) ? riskMap.get(k)! : globalProb;
    if (risk < bestRisk) {
      bestRisk = risk;
      best = cell;
    }
  }

  return { safeClicks: [], mineFlags: [], guess: best };
}
