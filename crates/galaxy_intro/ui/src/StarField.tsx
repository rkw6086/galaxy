import { useEffect, useRef } from "react";

const DESCENT_START_SECONDS = 3.5;
const CORE_REVEAL_SECONDS = 14;
const ARRIVAL_SECONDS = 16.25;
const palette = ["#bed8ff", "#9cb0ff", "#e0ccff", "#ffebd6", "#ffffff"];
export type Scene = "starting" | "flying" | "landed";

function smooth(start: number, end: number, value: number) {
  const t = Math.max(0, Math.min(1, (value - start) / (end - start)));
  return t * t * (3 - 2 * t);
}

function seededRandom(seed: number) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}

const random = seededRandom(41592);
const sky = Array.from({ length: 390 }, () => ({
  x: random(), y: random(), size: 0.45 + 1.3 * random() ** 3,
  alpha: 0.18 + random() * 0.58, color: palette[Math.floor(random() * palette.length)],
}));
const nearStars = Array.from({ length: 360 }, () => ({
  x: random() * 2 - 1, y: random() * 2 - 1, z: 0.25 + random() * 2.5,
  size: 0.5 + random() ** 2, color: palette[Math.floor(random() * palette.length)],
}));

function cloudSprite(rgb: string) {
  const sprite = document.createElement("canvas");
  sprite.width = sprite.height = 64;
  const ctx = sprite.getContext("2d")!;
  const grad = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
  grad.addColorStop(0, "rgba(" + rgb + ",0.9)");
  grad.addColorStop(0.26, "rgba(" + rgb + ",0.52)");
  grad.addColorStop(0.65, "rgba(" + rgb + ",0.13)");
  grad.addColorStop(1, "rgba(" + rgb + ",0)");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 64, 64);
  return sprite;
}

// Paint the dust and the millions-of-stars impression once. The camera can
// rotate and project this disc without repainting thousands of clouds per frame.
function galaxyDisc() {
  const disc = document.createElement("canvas");
  disc.width = disc.height = 1200;
  const ctx = disc.getContext("2d")!;
  const noise = seededRandom(10347);
  const clouds = ["82,111,240", "149,140,245", "204,126,201", "255,206,165"].map(cloudSprite);
  ctx.translate(600, 600);
  ctx.globalCompositeOperation = "lighter";
  for (let i = 0; i < 11500; i++) {
    const radius = 0.012 + 0.95 * noise() ** 0.82;
    // Two logarithmic arms, with narrower branches and a looser halo.
    const spread = noise() + noise() + noise() - 1.5;
    const angle = (i % 2) * Math.PI + 3.8 * Math.log(0.2 + radius * 1.8)
      + spread * (i % 7 === 0 ? 2.7 : 0.37) + (i % 5 === 0 ? 0.5 : 0);
    const x = 555 * radius * Math.cos(angle);
    const y = 555 * radius * Math.sin(angle);
    const fade = (1 - smooth(0.64, 1, radius)) * smooth(0, 0.045, radius);
    if (i < 2100) {
      const size = 18 + (1 - radius) * 35 + noise() * 49;
      const cloud = radius < 0.25 ? clouds[3] : clouds[i % 11 === 0 ? 2 : i % 2];
      ctx.globalAlpha = (0.065 + noise() * 0.095) * fade;
      ctx.drawImage(cloud, x - size / 2, y - size / 2, size, size);
    } else {
      const size = 0.45 + noise() ** 4 * 2.5;
      ctx.globalAlpha = (0.2 + noise() * 0.75) * fade;
      ctx.fillStyle = palette[Math.floor(noise() * palette.length)];
      ctx.fillRect(x, y, size, size);
    }
  }
  const core = ctx.createRadialGradient(0, 0, 0, 0, 0, 174);
  core.addColorStop(0, "#fff5e6");
  core.addColorStop(0.09, "#ffdfbde8");
  core.addColorStop(0.28, "#e6b9ad91");
  core.addColorStop(0.65, "#ab95b32d");
  core.addColorStop(1, "#8977ae00");
  ctx.globalAlpha = 1;
  ctx.fillStyle = core;
  ctx.fillRect(-174, -174, 348, 348);
  return disc;
}

function drawScene(ctx: CanvasRenderingContext2D, width: number, height: number,
                   time: number, disc: HTMLCanvasElement | null) {
  ctx.clearRect(0, 0, width, height);
  const reveal = smooth(-0.6, 1.5, time);
  for (const star of sky) {
    ctx.globalAlpha = star.alpha * reveal;
    ctx.fillStyle = star.color;
    ctx.fillRect(star.x * width, star.y * height, star.size, star.size);
  }

  const arrival = smooth(CORE_REVEAL_SECONDS, ARRIVAL_SECONDS, time);
  if (disc && time < ARRIVAL_SECONDS) {
    const flight = Math.max(0, (time - DESCENT_START_SECONDS) / (ARRIVAL_SECONDS - DESCENT_START_SECONDS));
    // Ease into the approach, then cover equal ratios of distance so the
    // camera keeps moving visibly from the outer arms all the way to the core.
    const travel = flight * flight * (2 - flight);
    const size = Math.min(width * 1.18, height * 1.65);
    const zoom = 16 ** travel;
    ctx.save();
    ctx.translate(width / 2, height / 2);
    ctx.rotate(-0.27 + 0.10 * flight);
    ctx.scale(zoom, zoom * (0.65 + 0.25 * flight));
    ctx.rotate(-0.6 + time * 0.095 + flight ** 2 * 0.62);
    ctx.globalAlpha = smooth(-0.12, 1.85, time) * (1 - arrival);
    ctx.drawImage(disc, -size / 2, -size / 2, size, size);
    ctx.restore();

    // The nearer stars accelerate past the camera with individual depth.
    const distance = 1.5 * travel;
    const scale = Math.max(width, height) * 0.69;
    ctx.lineCap = "round";
    for (const star of nearStars) {
      const depth = star.z - distance;
      if (depth <= 0.08) continue;
      const x = width / 2 + star.x * scale / depth;
      const y = height / 2 + star.y * scale / depth;
      if (x < -20 || y < -20 || x > width + 20 || y > height + 20) continue;
      ctx.globalAlpha = smooth(0.55, 2.6, time) * (1 - arrival) * Math.min(0.86, 0.55 / depth);
      ctx.strokeStyle = star.color;
      ctx.lineWidth = Math.min(3.5, star.size / depth);
      const tailDepth = depth + 0.095 * travel;
      ctx.beginPath();
      ctx.moveTo(width / 2 + star.x * scale / tailDepth, height / 2 + star.y * scale / tailDepth);
      ctx.lineTo(x + 0.35, y + 0.35);
      ctx.stroke();
    }
  }
  ctx.globalAlpha = 1;
}

export function StarField({ scene, onArrival }: { scene: Scene; onArrival: () => void }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) {
      if (scene === "flying") onArrival();
      return;
    }
    const disc = scene === "flying" ? galaxyDisc() : null;
    let elapsed = scene === "landed" ? ARRIVAL_SECONDS : 0;
    let frame = 0;
    let previous: number | null = null;
    let lastDraw = -Infinity;

    const draw = () => {
      const { clientWidth: width, clientHeight: height } = canvas;
      const dpr = Math.min(window.devicePixelRatio || 1, 2, 2560 / Math.max(width, height, 1));
      const pixelWidth = Math.max(1, Math.round(width * dpr));
      const pixelHeight = Math.max(1, Math.round(height * dpr));
      if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
        canvas.width = pixelWidth;
        canvas.height = pixelHeight;
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      drawScene(ctx, width, height, elapsed, disc);
    };
    const tick = (now: number) => {
      if (previous !== null) elapsed += Math.min((now - previous) / 1000, 0.15);
      previous = now;
      if (elapsed >= ARRIVAL_SECONDS) {
        onArrival();
        return;
      }
      if (now - lastDraw >= 1000 / 30) {
        draw();
        lastDraw = now;
      }
      frame = requestAnimationFrame(tick);
    };
    const schedule = () => {
      cancelAnimationFrame(frame);
      previous = null;
      if (scene === "flying" && !document.hidden) frame = requestAnimationFrame(tick);
    };
    draw();
    schedule();
    const observer = new ResizeObserver(draw);
    observer.observe(canvas);
    document.addEventListener("visibilitychange", schedule);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      document.removeEventListener("visibilitychange", schedule);
    };
  }, [scene, onArrival]);

  return <canvas ref={ref} className="sky" aria-hidden="true" />;
}
