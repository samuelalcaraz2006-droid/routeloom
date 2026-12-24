import type { NodeProps } from "@xyflow/react";

export interface CanvasZoneFrameData extends Record<string, unknown> {
  zone: string;
  count: number;
  width: number;
  height: number;
}

export function CanvasZoneFrame({ data }: NodeProps) {
  const { zone, count, width, height } = data as CanvasZoneFrameData;

  return (
    <div
      data-zone-frame={zone}
      aria-hidden="true"
      className="pointer-events-none select-none rounded-[18px] border border-dashed"
      style={{
        width,
        height,
        backgroundColor: "color-mix(in srgb, var(--surface-s2) 55%, transparent)",
        borderColor: "var(--outline-high)",
      }}
    >
      <div
        className="inline-flex items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-semibold"
        style={{
          margin: "10px 0 0 12px",
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-med)",
          color: "var(--text-med)",
        }}
      >
        <span className="truncate">{zone}</span>
        <span
          className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
          style={{
            backgroundColor: "var(--surface-s2)",
            color: "var(--text-low)",
          }}
        >
          {count}
        </span>
      </div>
    </div>
  );
}
