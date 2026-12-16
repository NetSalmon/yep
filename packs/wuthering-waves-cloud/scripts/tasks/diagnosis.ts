import { defineTask } from "yep";
import { WWRegions, tryFindAndMark } from "../shared/ww";

/**
 * 参考 ok-wuthering-waves 的 DiagnosisTask：
 * 截取当前云鸣潮画面，检查分辨率、核心模板匹配分数并保存诊断截图。
 */
export default defineTask({
  id: "diagnosis",
  name: "画面与模板诊断",
  description: "截取当前云鸣潮视口，测试 COCO 模板匹配并输出诊断日志",
  config: {
    threshold: {
      type: "number",
      label: "匹配阈值 (0.5 - 0.99)",
      default: 0.85,
      min: 0.5,
      max: 0.99,
    },
    saveScreenshot: {
      type: "boolean",
      label: "保存诊断截图",
      default: true,
    },
  },
  async run(ctx) {
    const frame = await ctx.capture.frame(
      ctx.config.saveScreenshot ? "ww_diagnosis" : undefined
    );
    ctx.log.info(`云鸣潮诊断截图完成: ${frame.width}x${frame.height}`, {
      savedPath: frame.savedPath,
    });

    const enterHit = await tryFindAndMark(
      ctx,
      "cloud_enter_game",
      WWRegions.cloudEnterButton,
      ctx.config.threshold,
      "#38bdf8"
    );
    const skipHit = await tryFindAndMark(
      ctx,
      "dialog_skip",
      WWRegions.dialogSkip,
      ctx.config.threshold,
      "#22c55e"
    );
    const pickHit = await tryFindAndMark(
      ctx,
      "pick_f_icon",
      WWRegions.pickPrompt,
      ctx.config.threshold,
      "#f59e0b"
    );

    ctx.log.info("模板诊断结果", {
      cloud_enter_game: enterHit ? Number(enterHit.score.toFixed(3)) : null,
      dialog_skip: skipHit ? Number(skipHit.score.toFixed(3)) : null,
      pick_f_icon: pickHit ? Number(pickHit.score.toFixed(3)) : null,
    });

    await ctx.notify.send(
      `云鸣潮诊断完成 (${frame.width}x${frame.height})`
    );
  },
});
