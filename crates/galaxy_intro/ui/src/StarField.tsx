import { useEffect, useRef } from "react";

type Star = {
  x: number;
  y: number;
  radius: number;
  opacity: number;
  appears: number;
  color: string;
  inSpiral: boolean;
};

// A fixed sky keeps the spiral in place when the welcome window is resized.
function makeStars(): Star[] {
  let seed = 41592;
  const random = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  const colors = ["#d3dcff", "#b2c5ed", "#9ea5e9", "#ffe6d6", "#f7f4ff"];
  return Array.from({ length: 1850 }, (_, i) => {
    const inSpiral = i >= 210;
    const distance = 0.025 + 0.475 * Math.sqrt(random());
    const spread = (random() + random() + random() - 1.5) * (0.06 + distance * 0.4);
    const angle = ((i % 3) * 2 * Math.PI) / 3 + distance * 8 + spread;
    const x = distance * Math.cos(angle);
    const y = distance * Math.sin(angle) * 0.53;
    return {
      x: inSpiral ? x * 0.95 + y * 0.31 : random() - 0.5,
      y: inSpiral ? -x * 0.31 + y * 0.95 : random() - 0.5,
      radius: 0.36 + 1.12 * random() ** 3,
      opacity: 0.18 + 0.8 * random(),
      appears: inSpiral ? 0.4 + distance * 4 + random() * 1.75 : random() * 2,
      color: colors[Math.floor(random() * colors.length)],
      inSpiral,
    };
  });
}

const stars = makeStars();

export function StarField({ reducedMotion }: { reducedMotion: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const start = performance.now();
    let frame = 0;
    let lastDraw = -Infinity;

    function draw(now: number) {
      const { clientWidth: width, clientHeight: height } = canvas!;
      // Bound backing storage on large and Retina displays.
      const dpr = Math.min(window.devicePixelRatio || 1, 2, 2560 / Math.max(width, height, 1));
      const pixelWidth = Math.max(1, Math.round(width * dpr));
      const pixelHeight = Math.max(1, Math.round(height * dpr));
      if (canvas!.width !== pixelWidth || canvas!.height !== pixelHeight) {
        canvas!.width = pixelWidth;
        canvas!.height = pixelHeight;
      }
      const ctx = context!;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, width, height);
      const time = reducedMotion ? 8 : (now - start) / 1000;
      const scale = Math.min(width * 1.08, height * 1.6, 1460);
      for (const star of stars) {
        const progress = Math.max(0, Math.min(1, (time - star.appears) / 1.25));
        if (progress === 0) continue;
        const x = width / 2 + star.x * (star.inSpiral ? scale : width);
        const y = height / 2 + star.y * (star.inSpiral ? scale : height);
        ctx.globalAlpha = star.opacity * progress * progress * (3 - 2 * progress);
        ctx.fillStyle = star.color;
        const radius = star.radius;
        ctx.fillRect(x - radius / 2, y - radius / 2, radius, radius);
        if (radius > 1.42) {
          ctx.globalAlpha *= 0.35;
          ctx.fillRect(x - radius * 1.6, y - 0.3, radius * 3.2, 0.6);
          ctx.fillRect(x - 0.3, y - radius * 1.6, 0.6, radius * 3.2);
        }
      }
      ctx.globalAlpha = 1;
    }

    const animate = (now: number) => {
      if (now - lastDraw >= 32) {
        draw(now);
        lastDraw = now;
      }
      if (!reducedMotion && now - start < 6000) frame = requestAnimationFrame(animate);
    };
    animate(start);
    const observer = new ResizeObserver(() => draw(performance.now()));
    observer.observe(canvas);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [reducedMotion]);

  return <canvas ref={ref} className="sky" aria-hidden="true" />;
}
