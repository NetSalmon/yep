import { defineTask, Box, ColorProbe, BoxRect } from "yep";
import { solveBoard } from "../shared/solver";

interface DifficultySpec {
  rows: number;
  cols: number;
  mines: number;
}

const DIFFICULTIES: Record<string, DifficultySpec> = {
  "基础 (9x9)": { rows: 9, cols: 9, mines: 10 },
  "中级 (16x16)": { rows: 16, cols: 16, mines: 40 },
  "专家 (30x16)": { rows: 16, cols: 30, mines: 99 },
};

const CELL_PROBES: ColorProbe[] = [
  // Bright white left bevel -> raised unrevealed cell
  {
    name: "whiteBevel",
    range: { r: [242, 255], g: [242, 255], b: [242, 255] },
    subRect: [0.0, 0.0, 0.14, 0.84],
  },
  // 1: pure blue (0, 0, 255)
  {
    name: "blue1",
    range: { r: [0, 40], g: [0, 40], b: [195, 255] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 2: green (0, 128, 0)
  {
    name: "green2",
    range: { r: [0, 40], g: [95, 165], b: [0, 40] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 3 / flag / exploded mine: bright red (255, 0, 0)
  {
    name: "red",
    range: { r: [195, 255], g: [0, 40], b: [0, 40] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 4: dark navy blue (0, 0, 128)
  {
    name: "navy4",
    range: { r: [0, 40], g: [0, 40], b: [90, 165] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 5: maroon (128, 0, 0)
  {
    name: "maroon5",
    range: { r: [90, 165], g: [0, 40], b: [0, 40] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 6: teal (0, 128, 128)
  {
    name: "teal6",
    range: { r: [0, 40], g: [90, 165], b: [90, 165] },
    subRect: [0.16, 0.14, 0.84, 0.86],
  },
  // 7 / mine / flag pole: black (0, 0, 0)
  {
    name: "black",
    range: { r: [0, 35], g: [0, 35], b: [0, 35] },
    subRect: [0.18, 0.16, 0.82, 0.84],
  },
  // 8: dark gray (128, 128, 128) in inner center (excluding cell borders)
  {
    name: "gray8",
    range: { r: [110, 145], g: [110, 145], b: [110, 145] },
    subRect: [0.22, 0.22, 0.78, 0.78],
  },
];

function classifyCell(m: Record<string, number>): { state: number; exploded: boolean } {
  const raised = (m.whiteBevel ?? 0) > 0.45;
  const red = m.red ?? 0;
  const black = m.black ?? 0;

  if (raised) {
    // Flag has bright red triangle + black pole on top of raised cell
    if (red > 0.04 && black > 0.02) {
      return { state: -1, exploded: false };
    }
    return { state: -2, exploded: false };
  }

  // Exploded mine has bright red background (> 48%) + black bomb body
  if (red > 0.48 && black > 0.1) {
    return { state: -9, exploded: true };
  }
  // Revealed unexploded mine has large black bomb body (> 22%)
  if (black > 0.22) {
    return { state: -9, exploded: true };
  }

  if ((m.blue1 ?? 0) > 0.04) return { state: 1, exploded: false };
  if ((m.green2 ?? 0) > 0.04) return { state: 2, exploded: false };
  if (red > 0.04) return { state: 3, exploded: false };
  if ((m.navy4 ?? 0) > 0.04) return { state: 4, exploded: false };
  if ((m.maroon5 ?? 0) > 0.04) return { state: 5, exploded: false };
  if ((m.teal6 ?? 0) > 0.04) return { state: 6, exploded: false };
  if (black > 0.04) return { state: 7, exploded: false };
  if ((m.gray8 ?? 0) > 0.06) return { state: 8, exploded: false };

  return { state: 0, exploded: false };
}

export default defineTask({
  id: "auto_play",
  name: "自动扫雷直到胜利",
  description: "自动识别 minesweeper.cn 棋盘、约束推理并点击安全格，踩雷自动重开直到通关",
  config: {
    difficulty: {
      type: "select",
      label: "难度",
      options: ["基础 (9x9)", "中级 (16x16)", "专家 (30x16)"],
      default: "基础 (9x9)",
    },
    maxAttempts: {
      type: "number",
      label: "最大尝试局数",
      default: 10,
      min: 1,
      max: 50,
    },
    flagMines: {
      type: "boolean",
      label: "右键标雷",
      default: true,
    },
    clickDelayMs: {
      type: "number",
      label: "点击间隔 (ms)",
      default: 20,
      min: 0,
      max: 300,
    },
  },

  async run(ctx) {
    const spec = DIFFICULTIES[ctx.config.difficulty] ?? DIFFICULTIES["基础 (9x9)"];
    ctx.log.info(`启动自动扫雷: ${ctx.config.difficulty}`, spec);

    // Wait for page & unique yellow smiley face (#ffff00) to appear
    let faceBox: BoxRect | null = null;
    let frameW = 1280;
    let frameH = 720;

    for (let i = 0; i < 30; i++) {
      const f = await ctx.capture.frame();
      frameW = f.width;
      frameH = f.height;
      faceBox = await ctx.vision.findColorBounds(
        { r: [230, 255], g: [230, 255], b: [0, 60] },
        Box.normalized(0.2, 0.05, 0.6, 0.25)
      );
      if (faceBox && faceBox.width * frameW >= 10) {
        break;
      }
      await ctx.sleep(250);
    }

    if (!faceBox) {
      throw new Error("未检测到 minesweeper.cn 笑脸图标");
    }

    const computeGeometry = (fb: BoxRect, fw: number, fh: number) => {
      const faceCenterX = fb.x + fb.width * 0.5;
      const faceCenterY = fb.y + fb.height * 0.5;
      // Yellow circle inside smiley is 15x15 CSS px at 100% scale; cell is 25x25 CSS px
      const scale = (fb.width * fw) / 15.0;
      const cellW = (25.0 * scale) / fw;
      const cellH = (25.0 * scale) / fh;
      const boardW = spec.cols * cellW;
      const boardH = spec.rows * cellH;
      const boardX = faceCenterX - boardW * 0.5;
      const boardY = faceCenterY + (27.0 * scale) / fh;
      return {
        scale,
        smileyX: faceCenterX,
        smileyY: faceCenterY,
        boardBox: Box.normalized(boardX, boardY, boardW, boardH),
      };
    };

    // Switch difficulty if not default 9x9
    if (ctx.config.difficulty !== "基础 (9x9)") {
      const { scale, smileyX, smileyY } = computeGeometry(faceBox, frameW, frameH);
      const linkY = smileyY - (48 * scale) / frameH;
      const offsetPx = ctx.config.difficulty === "中级 (16x16)" ? -42 : -6;
      const linkX = smileyX + (offsetPx * scale) / frameW;
      await ctx.input.click(linkX, linkY, "left");
      await ctx.sleep(350);
      const f2 = await ctx.capture.frame();
      frameW = f2.width;
      frameH = f2.height;
      faceBox = await ctx.vision.findColorBounds(
        { r: [230, 255], g: [230, 255], b: [0, 60] },
        Box.normalized(0.2, 0.05, 0.6, 0.25)
      );
      if (!faceBox) {
        throw new Error("切换难度后未检测到笑脸图标");
      }
    }

    const { scale, smileyX, smileyY, boardBox } = computeGeometry(faceBox, frameW, frameH);

    ctx.debug.drawBox(boardBox, { label: `Board ${spec.cols}x${spec.rows}`, color: "#38bdf8" });
    ctx.log.info("棋盘定位完成", { boardBox, scale: Number(scale.toFixed(2)) });

    const cellCenter = (r: number, c: number): [number, number] => [
      boardBox.x + ((c + 0.5) / spec.cols) * boardBox.width,
      boardBox.y + ((r + 0.5) / spec.rows) * boardBox.height,
    ];

    for (let attempt = 1; attempt <= ctx.config.maxAttempts; attempt++) {
      ctx.log.info(`=== 第 ${attempt}/${ctx.config.maxAttempts} 局开始 ===`);

      // Click smiley face to ensure fresh board
      await ctx.input.click(smileyX, smileyY, "left");
      await ctx.sleep(120);

      let step = 0;
      let won = false;
      let lost = false;

      while (step < 500) {
        step++;
        await ctx.capture.frame();
        const samples = await ctx.vision.sampleGrid(boardBox, spec.rows, spec.cols, CELL_PROBES);

        const board: number[][] = [];
        let revealedSafe = 0;
        let unknownCount = 0;

        for (let r = 0; r < spec.rows; r++) {
          const row: number[] = [];
          for (let c = 0; c < spec.cols; c++) {
            const cls = classifyCell(samples[r * spec.cols + c]);
            if (cls.exploded) {
              lost = true;
            }
            if (cls.state >= 0) revealedSafe++;
            if (cls.state === -2) unknownCount++;
            row.push(cls.state);
          }
          board.push(row);
        }

        if (lost) {
          ctx.log.warn(`第 ${attempt} 局在第 ${step} 步踩雷，准备重开`);
          break;
        }

        const targetSafe = spec.rows * spec.cols - spec.mines;
        if (revealedSafe >= targetSafe || unknownCount === 0) {
          won = true;
          break;
        }

        const decision = solveBoard(board, spec.rows, spec.cols, spec.mines);

        if (decision.mineFlags.length > 0 && ctx.config.flagMines) {
          for (const pos of decision.mineFlags) {
            const [cx, cy] = cellCenter(pos.r, pos.c);
            await ctx.input.click(cx, cy, "right");
            if (ctx.config.clickDelayMs > 0) await ctx.sleep(ctx.config.clickDelayMs);
          }
        }

        if (decision.safeClicks.length > 0) {
          for (const pos of decision.safeClicks) {
            const [cx, cy] = cellCenter(pos.r, pos.c);
            await ctx.input.click(cx, cy, "left");
            if (ctx.config.clickDelayMs > 0) await ctx.sleep(ctx.config.clickDelayMs);
          }
        } else if (decision.mineFlags.length === 0 && decision.guess) {
          const [cx, cy] = cellCenter(decision.guess.r, decision.guess.c);
          ctx.log.debug(`第 ${step} 步概率选格 (${decision.guess.r}, ${decision.guess.c})`);
          await ctx.input.click(cx, cy, "left");
          if (ctx.config.clickDelayMs > 0) await ctx.sleep(ctx.config.clickDelayMs);
        } else if (decision.mineFlags.length === 0) {
          ctx.log.warn("无可行动作，结束本局");
          break;
        }

        await ctx.sleep(30);
      }

      if (won) {
        const winFrame = await ctx.capture.frame(`win_attempt_${attempt}`);
        ctx.log.info(`🎉 扫雷胜利！第 ${attempt} 局通关，共 ${step} 轮推理`, {
          savedPath: winFrame.savedPath,
        });
        await ctx.notify.send(`扫雷通关！(${ctx.config.difficulty}, 第 ${attempt} 局)`);
        return;
      }
    }

    throw new Error(`在 ${ctx.config.maxAttempts} 局内未能通关`);
  },
});
