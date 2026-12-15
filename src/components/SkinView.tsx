import { useEffect, useRef } from "react";
import { SkinViewer, WalkingAnimation } from "skinview3d";

export default function SkinView({ skin, width = 220, height = 320 }: { skin: string; width?: number; height?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const viewer = useRef<SkinViewer | null>(null);
  useEffect(() => {
    viewer.current = new SkinViewer({ canvas: ref.current!, width, height });
    viewer.current.animation = new WalkingAnimation();
    viewer.current.autoRotate = true;
    viewer.current.autoRotateSpeed = 0.6;
    return () => viewer.current?.dispose();
  }, []);
  useEffect(() => { if (skin) viewer.current?.loadSkin(skin).catch(() => {}); }, [skin]);
  return <canvas ref={ref} />;
}
