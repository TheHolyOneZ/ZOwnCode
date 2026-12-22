let probe: HTMLSpanElement | null = null;
let pixel: CanvasRenderingContext2D | null = null;

export function resolveColor(expr: string): string {
  if (!probe) {
    probe = document.createElement("span");
    probe.style.display = "none";
    document.body.appendChild(probe);
  }
  probe.style.color = "";
  probe.style.color = expr;
  const computed = getComputedStyle(probe).color;
  if (!pixel)
    pixel = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!pixel || !computed) return computed;
  pixel.clearRect(0, 0, 1, 1);
  pixel.fillStyle = "#000";
  pixel.fillStyle = computed;
  pixel.fillRect(0, 0, 1, 1);
  const [r, g, b] = pixel.getImageData(0, 0, 1, 1).data;
  return `rgb(${r}, ${g}, ${b})`;
}
