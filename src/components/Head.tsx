import { useEffect, useRef } from "react";
export default function Head({ src, size = 64 }: { src: string; size?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const img = new Image();
    img.onload = () => { const c = ref.current!.getContext("2d")!; c.imageSmoothingEnabled = false; c.clearRect(0, 0, size, size); c.drawImage(img, 8, 8, 8, 8, 0, 0, size, size); c.drawImage(img, 40, 8, 8, 8, 0, 0, size, size); };
    img.src = src;
  }, [src]);
  return <canvas ref={ref} width={size} height={size} className="rounded-lg" />;
}
