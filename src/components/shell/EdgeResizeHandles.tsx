import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "../../lib/tauri";

type ResizeDirection =
  | "East"
  | "North"
  | "NorthEast"
  | "NorthWest"
  | "South"
  | "SouthEast"
  | "SouthWest"
  | "West";

interface EdgeResizeHandlesProps {
  disabled?: boolean;
}

const RESIZE_ZONES: { direction: ResizeDirection; className: string }[] = [
  { direction: "North", className: "resize-handle--n" },
  { direction: "South", className: "resize-handle--s" },
  { direction: "East", className: "resize-handle--e" },
  { direction: "West", className: "resize-handle--w" },
  { direction: "NorthWest", className: "resize-handle--nw" },
  { direction: "NorthEast", className: "resize-handle--ne" },
  { direction: "SouthWest", className: "resize-handle--sw" },
  { direction: "SouthEast", className: "resize-handle--se" },
];

export function EdgeResizeHandles({ disabled = false }: EdgeResizeHandlesProps) {
  if (!isTauriRuntime() || disabled) {
    return null;
  }

  const handlePointerDown = (direction: ResizeDirection) => (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    getCurrentWindow()
      .startResizeDragging(direction)
      .catch(() => {});
  };

  return (
    <>
      {RESIZE_ZONES.map((zone) => (
        <div
          key={zone.direction}
          className={`resize-handle ${zone.className}`}
          aria-hidden="true"
          onPointerDown={handlePointerDown(zone.direction)}
        />
      ))}
    </>
  );
}
