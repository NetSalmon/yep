import { Box } from "yep";

export interface TargetArea {
  name: string;
  box: Box;
}

export function centerTarget(name: string): TargetArea {
  return {
    name,
    box: Box.normalized(0.4, 0.4, 0.2, 0.2),
  };
}
