import type { Attached } from "@/features/composer/attachments";

export interface PointedAt {
  tag: string;
  name: string;
  text: string;
  html: string;
  selector: string;
  style: string;
  box: [number, number, number, number];
  view: [number, number];
  file: string;
  line: number;
  around: boolean;
  component: string;
}

const KIND: Record<string, string> = {
  a: "Link",
  button: "Button",
  img: "Picture",
  svg: "Icon",
  video: "Video",
  input: "Field",
  textarea: "Field",
  select: "Choice",
  label: "Label",
  p: "Text",
  span: "Text",
  li: "List entry",
  ul: "List",
  ol: "List",
  table: "Table",
  nav: "Navigation",
  header: "Header",
  footer: "Footer",
  form: "Form",
  section: "Section",
  main: "Main part",
  body: "Whole page",
};

const text = (v: unknown, most: number) => (typeof v === "string" ? v.slice(0, most) : "");
const numbers = (v: unknown, n: number) =>
  Array.from({ length: n }, (_, i) => {
    const x = Array.isArray(v) ? Number(v[i]) : 0;
    return Number.isFinite(x) ? Math.round(x) : 0;
  });

export function readPointed(v: unknown): PointedAt | null {
  if (!v || typeof v !== "object") return null;
  const m = v as Record<string, unknown>;
  const tag = text(m.tag, 40);
  if (!tag) return null;
  return {
    tag,
    name: text(m.name, 120),
    text: text(m.text, 160),
    html: text(m.html, 1500),
    selector: text(m.selector, 600),
    style: text(m.style, 1200),
    box: numbers(m.box, 4) as PointedAt["box"],
    view: numbers(m.view, 2) as PointedAt["view"],
    file: text(m.file, 400),
    line: numbers([m.line], 1)[0],
    around: m.around === true,
    component: text(m.component, 200),
  };
}

export function calledBy(p: PointedAt): string {
  const kind = KIND[p.tag] ?? (/^h[1-6]$/.test(p.tag) ? "Heading" : "");
  const said = p.text.length > 32 ? `${p.text.slice(0, 31).trimEnd()}…` : p.text;
  if (p.tag === "body") return KIND.body;
  if (!said) return kind ? `${kind} (${p.name})` : p.name;
  return `${kind || p.name} “${said}”`;
}

export interface PageAt {
  address: string;
  file?: string;
}

export function asAttachment(p: PointedAt, page: PageAt): Extract<Attached, { kind: "file" }> {
  const [x, y, w, h] = p.box;
  const source = p.file && `${p.file}${p.line ? `:${p.line}` : ""}`;
  const facts = [
    `Selector: ${p.selector}`,
    p.component && `Component: ${p.component}`,
    source && `${p.around ? "Used inside" : "Source, as the page reports it"}: ${source}`,
    page.file && `The page's own file: ${page.file}`,
    `Size: ${w} × ${h} px, at ${x}, ${y} in a window of ${p.view[0]} × ${p.view[1]} px`,
    p.style && `Style now: ${p.style}`,
  ].filter(Boolean);
  const content = [
    `The user clicked on this part of the page ${page.address} in the live preview. Their message is about it.`,
    p.html,
    facts.join("\n"),
  ].join("\n\n");
  return {
    kind: "file",
    name: calledBy(p).replace(/[\\/"<>]/g, " "),
    content,
    size: content.length,
    truncated: false,
  };
}
