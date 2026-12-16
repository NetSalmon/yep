import { defineTask } from "yep";
import { WWRegions, tryFindAndMark } from "../shared/ww";

/**
 * 参考 ok-wuthering-waves 的 AutoLoginTask（云游戏轻量测试版）：
 * 检测云鸣潮入口按钮并点击进入游戏，支持超时配置。
 */
export default defineTask({
  id: "auto_login",
  name: "云鸣潮自动进入测试",
  description: "识别云游戏“进入游戏”按钮并点击，验证捕获与输入链路",
  config: {
    timeoutSec: {
      type: "number",
      label: "等待按钮超时（秒）",
      default: 15,
      min: 1,
      max: 120,
    },
    clickCenterFallback: {
      type: "boolean",
      label: "未识别到模板时点击预设按钮中心（仅测试用）",
      default: false,
    },
  },
  async run(ctx) {
    ctx.log.info("开始云鸣潮自动进入测试", {
      timeoutSec: ctx.config.timeoutSec,
    });

    const deadline = Date.now() + ctx.config.timeoutSec * 1000;
    while (Date.now() < deadline) {
      const hit = await tryFindAndMark(
        ctx,
        "cloud_enter_game",
        WWRegions.cloudEnterButton,
        0.82,
        "#38bdf8"
      );
      if (hit) {
        ctx.log.info("识别到 cloud_enter_game，执行点击", {
          score: hit.score,
        });
        await ctx.input.clickBox(hit);
        await ctx.sleep(800);
        await ctx.notify.send("云鸣潮：已点击进入游戏按钮");
        return;
      }
      await ctx.sleep(300);
    }

    if (ctx.config.clickCenterFallback) {
      ctx.log.warn("超时未匹配到模板，执行预设区域中心点击测试");
      ctx.debug.drawBox(WWRegions.cloudEnterButton, {
        label: "fallback_enter",
        color: "#f59e0b",
      });
      await ctx.input.clickBox(WWRegions.cloudEnterButton);
      return;
    }

    ctx.log.warn("超时未检测到 cloud_enter_game 按钮，请先用 MCP 替换真实模板截图");
  },
});
