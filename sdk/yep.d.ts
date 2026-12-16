declare module "yep" {
  export interface BoxRect {
    x: number;
    y: number;
    width: number;
    height: number;
  }

  export class Box implements BoxRect {
    x: number;
    y: number;
    width: number;
    height: number;

    constructor(x: number, y: number, width: number, height: number);
    static normalized(x: number, y: number, width: number, height: number): Box;
    static fromPixels(
      x: number,
      y: number,
      width: number,
      height: number,
      frameWidth: number,
      frameHeight: number
    ): Box;
    center(): [number, number];
  }

  export type ConfigField =
    | {
        type: "number";
        label: string;
        default: number;
        min?: number;
        max?: number;
        description?: string;
      }
    | {
        type: "boolean";
        label: string;
        default: boolean;
        description?: string;
      }
    | {
        type: "string";
        label: string;
        default: string;
        description?: string;
      }
    | {
        type: "select";
        label: string;
        options: string[];
        default: string;
        description?: string;
      };

  export type ConfigSchema = Record<string, ConfigField>;

  export type InferConfig<S extends ConfigSchema> = {
    [K in keyof S]: S[K]["default"];
  };

  export interface FrameInfo {
    width: number;
    height: number;
    timestampMs: number;
    savedPath?: string;
  }

  export interface MatchOptions {
    threshold?: number;
    region?: BoxRect;
    maxResults?: number;
  }

  export interface WaitFeatureOptions extends MatchOptions {
    timeoutMs?: number;
    pollIntervalMs?: number;
  }

  export interface MatchHit extends BoxRect {
    name: string;
    score: number;
  }

  export interface ColorRange {
    r: [number, number];
    g: [number, number];
    b: [number, number];
  }

  export interface ColorProbe {
    name: string;
    range: ColorRange;
    /** Optional cell-local normalized sub-rect [x0, y0, x1, y1], defaults to [0, 0, 1, 1] */
    subRect?: [number, number, number, number];
  }

  export interface OcrBox {
    text: string;
    confidence: number;
    rect: BoxRect;
  }

  export type MouseButton = "left" | "right" | "middle";

  export interface TaskContext<TConfig = Record<string, unknown>> {
    readonly config: TConfig;
    sleep(ms: number): Promise<void>;
    log: {
      debug(message: string, data?: unknown): void;
      info(message: string, data?: unknown): void;
      warn(message: string, data?: unknown): void;
      error(message: string, data?: unknown): void;
    };
    capture: {
      frame(saveAs?: string): Promise<FrameInfo>;
    };
    vision: {
      findFeature(name: string, options?: MatchOptions): Promise<MatchHit | null>;
      findAll(name: string, options?: MatchOptions): Promise<MatchHit[]>;
      waitFeature(name: string, options?: WaitFeatureOptions): Promise<MatchHit>;
      colorRatio(region: BoxRect, range: ColorRange): Promise<number>;
      findColorBounds(range: ColorRange, region?: BoxRect): Promise<BoxRect | null>;
      sampleGrid(
        gridBox: BoxRect,
        rows: number,
        cols: number,
        probes: ColorProbe[]
      ): Promise<Array<Record<string, number>>>;
    };
    ocr: {
      read(region?: BoxRect): Promise<OcrBox[]>;
    };
    input: {
      click(x: number, y: number, button?: MouseButton): Promise<void>;
      clickBox(box: BoxRect, button?: MouseButton): Promise<void>;
      moveTo(x: number, y: number): Promise<void>;
      drag(
        fromX: number,
        fromY: number,
        toX: number,
        toY: number,
        durationMs?: number
      ): Promise<void>;
      keyTap(key: string, holdMs?: number): Promise<void>;
      scroll(x: number, y: number, deltaY: number): Promise<void>;
    };
    debug: {
      drawBox(
        box: BoxRect,
        options?: { label?: string; color?: string }
      ): void;
    };
    notify: {
      send(message: string): Promise<void>;
    };
  }

  export interface TaskDefinition<S extends ConfigSchema = ConfigSchema> {
    id: string;
    name: string;
    description?: string;
    config?: S;
    run(ctx: TaskContext<InferConfig<S>>): Promise<void> | void;
  }

  export function defineTask<S extends ConfigSchema = {}>(
    def: TaskDefinition<S>
  ): TaskDefinition<S>;
}
