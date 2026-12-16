import { defineTask } from "yep";
import { WWRegions, tryFindAndMark } from "../shared/ww";

/**
 * 参考 ok-wuthering-waves 的 AutoPickTask + 对话跳过（Trigger 后台触发任务）：
 * 每次轮询检测 F 拾取图标与剧情跳过按钮，命中则自动交互。
 */
export default defineTask({
  id: "auto_pick_and_skip",
  name: "自动拾取与跳过对话",
  description: "后台轮询检测 F 交互图标和剧情跳过按钮并自动触发",
  config: {
    enablePickF: {
      type: "boolean",
      label: "自动按 F 拾取/交互",
      default: true,
    },
    enableSkipDialog: {
      type: "boolean",
      label: "自动点击跳过对话",
      default: true,
    },
    threshold: {
      type: "number",
      label: "匹配阈值",
      default: 0.85,
      min: 0.6,
      max: 0.99,
    },
  },
  async run(ctx) {
    if (ctx.config.enableSkipDialog) {
      const skipHit = await tryFindAndMark(
        ctx,
        "dialog_skip",
        WWRegions.dialogSkip,
        ctx.config.threshold,
        "#22c55e"
      );
      if (skipHit) {
        ctx.log.info("检测到对话跳过按钮，执行点击", { score: skipHit.score });
        await ctx.input.clickBox(skipHit);
        return;
      }
    }

    if (ctx.config.enablePickF) {
      const pickHit = await tryFindAndMark(
        ctx,
        "pick_f_icon",
        WWRegions.pickPrompt,
        ctx.config.threshold,
        "#f59e0b"
      );
      if (pickHit) {
        ctx.log.info("检测到 F 拾取提示，触发按键 F", { score: pickHit.score });
        await ctx.input.keyTap("f", 40);
      }
    }
  },
});
