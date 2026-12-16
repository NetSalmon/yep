import { defineTask } from "yep";
import { centerTarget } from "../shared/helpers";

export default defineTask({
  id: "smoke",
  name: "Smoke Test",
  description: "Capture frame, draw debug box, click center, and send notification",
  config: {
    clicks: {
      type: "number",
      label: "点击次数",
      default: 2,
      min: 1,
      max: 10,
    },
    tag: {
      type: "string",
      label: "标签",
      default: "demo",
    },
  },
  async run(ctx) {
    ctx.log.info(`Starting smoke task [${ctx.config.tag}]`, {
      clicks: ctx.config.clicks,
    });

    const frame = await ctx.capture.frame("before_click");
    ctx.log.info(`Captured frame ${frame.width}x${frame.height}`, {
      savedPath: frame.savedPath,
    });

    const target = centerTarget("viewport_center");
    ctx.debug.drawBox(target.box, { label: target.name, color: "#38bdf8" });

    for (let i = 0; i < ctx.config.clicks; i++) {
      await ctx.input.clickBox(target.box);
      await ctx.sleep(20);
    }

    await ctx.input.keyTap("Enter", 10);
    await ctx.notify.send(`Smoke test finished (${ctx.config.clicks} clicks)`);
  },
});
