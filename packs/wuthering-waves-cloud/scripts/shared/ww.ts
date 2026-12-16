import { Box, TaskContext } from "yep";

/**
 * 鸣潮 16:9 归一化常用 UI 区域（参考 ok-wuthering-waves 的 BaseWWTask 布局约定）
 */
export const WWRegions = {
  /** 云游戏“启动/进入游戏”按钮常见区域 */
  cloudEnterButton: Box.normalized(0.35, 0.72, 0.30, 0.16),
  /** 剧情右上角/左上角跳过按钮区域 */
  dialogSkip: Box.normalized(0.02, 0.02, 0.16, 0.10),
  /** 右侧 F 拾取/交互提示区域 */
  pickPrompt: Box.normalized(0.58, 0.42, 0.18, 0.24),
  /** 右上角结晶波片（体力）显示区域 */
  staminaArea: Box.normalized(0.78, 0.02, 0.18, 0.07),
};

/**
 * 尝试匹配模板并在命中时绘制调试框，返回是否命中
 */
export async function tryFindAndMark(
  ctx: TaskContext,
  featureName: string,
  region: Box,
  threshold = 0.85,
  color = "#22c55e"
) {
  const hit = await ctx.vision.findFeature(featureName, {
    threshold,
    region,
  });
  if (hit) {
    ctx.debug.drawBox(hit, {
      label: `${featureName} (${hit.score.toFixed(2)})`,
      color,
    });
  }
  return hit;
}
