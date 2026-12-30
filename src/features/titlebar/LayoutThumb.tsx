import type { Arrangement, Dock, PanelId } from "@/lib/arrange";

const W = 132;
const H = 82;
const GAP = 2;

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

const bar = (r: Rect, y: number, w: number, fill = "var(--line-3)", h = 1.6, x = 4) => (
  <rect
    key={`${x}-${y}-${w}`}
    x={r.x + x}
    y={r.y + y}
    width={Math.max(0, w)}
    height={h}
    rx={0.8}
    fill={fill}
  />
);

function Inside({ id, r }: { id: PanelId; r: Rect }) {
  const wide = r.w - 8;
  const rows = Math.max(1, Math.min(9, Math.floor((r.h - 7) / 4.4)));
  const list = Array.from({ length: rows }, (_, i) => i);
  switch (id) {
    case "files":
      return list.map((i) =>
        bar(
          r,
          5 + i * 4.4,
          wide * [0.62, 0.5, 0.7, 0.42][i % 4],
          "var(--line-3)",
          1.6,
          i % 3 ? 7 : 4,
        ),
      );
    case "terminal":
      return (
        <>
          {bar(r, 5, Math.min(5, wide), "var(--mint)")}
          {rows > 1 && bar(r, 5, wide * 0.3, "var(--line-3)", 1.6, 11)}
          {rows > 2 && bar(r, 9.4, wide * 0.55)}
          {rows > 3 && bar(r, 13.8, 5, "var(--mint)")}
        </>
      );
    case "changes":
      return list.map((i) =>
        bar(
          r,
          5 + i * 4.4,
          wide * [0.7, 0.85, 0.5, 0.65][i % 4],
          i % 4 === 1 ? "var(--mint)" : i % 4 === 2 ? "var(--rose)" : "var(--line-3)",
        ),
      );
    case "editor":
    case "project-editor":
      return list.map((i) =>
        bar(
          r,
          5 + i * 4.4,
          wide * [0.4, 0.62, 0.52, 0.3, 0.68][i % 5],
          ["var(--code-keyword)", "var(--line-3)", "var(--code-string)", "var(--code-call)"][i % 4],
          1.6,
          i % 5 === 0 ? 4 : 8,
        ),
      );
    case "page":
      return (
        <>
          <rect
            x={r.x + 4}
            y={r.y + 4.5}
            width={Math.max(4, r.w - 8)}
            height={Math.max(3, Math.min(8, r.h - 9))}
            rx={1.2}
            fill="var(--line-3)"
          />
          {rows > 3 && bar(r, 16, wide * 0.55, "var(--iris)")}
          {rows > 4 && bar(r, 20.4, wide * 0.8)}
        </>
      );
    case "plan":
      return list.map((i) => (
        <g key={i}>
          <circle cx={r.x + 5.5} cy={r.y + 6 + i * 4.8} r={1.2} fill="var(--iris)" />
          {bar(r, 5.2 + i * 4.8, wide * [0.5, 0.7, 0.4][i % 3], "var(--line-3)", 1.6, 9)}
        </g>
      ));
    case "cost":
    case "drain":
    case "time":
      return [0.4, 0.7, 0.5, 0.9, 0.6, 1].map((v, i) => {
        const w = wide / 8;
        const h = Math.max(2, (r.h - 12) * v);
        return (
          <rect
            key={v}
            x={r.x + 4 + i * w * 1.36}
            y={r.y + r.h - 5 - h}
            width={w}
            height={h}
            rx={0.8}
            fill={i === 5 ? "var(--iris)" : "var(--line-3)"}
          />
        );
      });
    case "tools":
    case "chats":
      return list.map((i) => (
        <g key={i}>
          <circle
            cx={r.x + 5.5}
            cy={r.y + 6 + i * 4.8}
            r={1.2}
            fill={i % 3 === 2 ? "var(--amber)" : "var(--mint)"}
          />
          {bar(r, 5.2 + i * 4.8, wide * [0.6, 0.45, 0.7][i % 3], "var(--line-3)", 1.6, 9)}
        </g>
      ));
    case "clock":
      return bar(r, r.h / 2 - 2, wide * 0.5, "var(--fg-3)", 4, wide * 0.25 + 4);
    case "limits":
    case "run": {
      const size = Math.min(r.w, r.h) * 0.3;
      return (
        <circle
          cx={r.x + r.w / 2}
          cy={r.y + r.h / 2}
          r={size}
          fill="none"
          stroke={id === "limits" ? "var(--iris)" : "var(--line-3)"}
          strokeWidth={1.8}
          pathLength={100}
          strokeDasharray={id === "limits" ? "72 100" : "3 5"}
        />
      );
    }
    default:
      return list.map((i) => bar(r, 5 + i * 4.4, wide * [0.8, 0.6, 0.72, 0.4][i % 4]));
  }
}

const sides = (d: Dock) => (d.open ? d.groups : []);

export function LayoutThumb({ of: a, rail }: { of: Arrangement; rail?: boolean }) {
  const pieces: { r: Rect; id?: PanelId }[] = [];
  const side = rail ? 6 : 17;
  let x = 3;
  let right = W - 3;
  const top = 3;
  let bottom = H - 3;
  const barAt = a.sidebar === "left" ? x : right - side;
  if (a.sidebar === "left") x += side + GAP;
  else right -= side + GAP;

  const below = sides(a.bottom);
  if (below.length > 0) {
    const h = Math.max(18, Math.min(34, (a.bottom.size / 880) * H * 1.15));
    const total = below.reduce((n, g) => n + g.share, 0);
    let at = x;
    for (const g of below) {
      const w = ((right - x - GAP * (below.length - 1)) * g.share) / total;
      pieces.push({ r: { x: at, y: bottom - h, w, h }, id: g.active });
      at += w + GAP;
    }
    bottom -= h + GAP;
  }
  const column = (d: Dock, from: number, w: number) => {
    const groups = sides(d);
    const total = groups.reduce((n, g) => n + g.share, 0);
    let y = top;
    for (const g of groups) {
      const h = ((bottom - top - GAP * (groups.length - 1)) * g.share) / total;
      pieces.push({ r: { x: from, y, w, h }, id: g.active });
      y += h + GAP;
    }
  };
  const width = (d: Dock) => {
    if (sides(d).length === 0) return 0;
    const wants = d.groups.some(
      (g) => g.active === "editor" || g.active === "project-editor" || g.active === "terminal",
    )
      ? d.wide
      : d.size;
    return Math.max(18, Math.min(56, wants / 11.5));
  };
  const [lw, rw] = [width(a.left), width(a.right)];
  const room = right - x - 30;
  const squeeze = lw + rw > room ? room / (lw + rw) : 1;
  if (lw) {
    column(a.left, x, lw * squeeze);
    x += lw * squeeze + GAP;
  }
  if (rw) {
    column(a.right, right - rw * squeeze, rw * squeeze);
    right -= rw * squeeze + GAP;
  }
  const chat = { x, y: top, w: right - x, h: bottom - top };
  const text = a.stage === "wide" ? chat.w * 0.84 : Math.min(chat.w * 0.78, 42);
  const from = chat.x + (chat.w - text) / 2;
  const dial = a.stage === "cockpit" && chat.w > 70 ? Math.min(8, (chat.w - text) / 4.6) : 0;
  return (
    <svg aria-hidden viewBox={`0 0 ${W} ${H}`} className="block w-full rounded-[5px]">
      <rect width={W} height={H} fill="var(--bg)" />
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <rect
          key={i}
          x={barAt + 1.5}
          y={7 + i * 6.6}
          width={rail ? 3 : [12, 9, 13, 8, 11, 10][i]}
          height={1.6}
          rx={0.8}
          fill="var(--line-2)"
        />
      ))}
      <rect x={chat.x} y={chat.y} width={chat.w} height={chat.h} rx={2.5} fill="var(--surface-2)" />
      {[0, 1, 2, 3].map(
        (i) =>
          chat.h > 30 + i * 5 && (
            <rect
              key={i}
              x={from}
              y={chat.y + 7 + i * 5}
              width={text * [0.9, 0.7, 0.82, 0.45][i]}
              height={1.8}
              rx={0.9}
              fill="var(--line-3)"
            />
          ),
      )}
      <rect
        x={from}
        y={chat.y + chat.h - 13}
        width={text}
        height={9}
        rx={2}
        fill="var(--surface-4)"
      />
      <rect
        x={from + text - 6.5}
        y={chat.y + chat.h - 10.5}
        width={4}
        height={4}
        rx={1}
        fill="var(--iris)"
      />
      {dial > 3 &&
        [chat.x + (from - chat.x) / 2, right - (right - from - text) / 2].map((cx, i) => (
          <circle
            key={cx}
            cx={cx}
            cy={chat.y + chat.h * 0.4}
            r={dial}
            fill="none"
            stroke={i ? "var(--line-3)" : "var(--iris)"}
            strokeWidth={1.6}
            pathLength={100}
            strokeDasharray={i ? "3 5" : "70 100"}
          />
        ))}
      {pieces.map(({ r, id }) => (
        <g key={`${r.x}-${r.y}`}>
          <rect x={r.x} y={r.y} width={r.w} height={r.h} rx={2.5} fill="var(--surface-3)" />
          {id && r.w > 12 && <Inside id={id} r={r} />}
        </g>
      ))}
    </svg>
  );
}
