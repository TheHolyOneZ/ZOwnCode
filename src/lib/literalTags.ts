export interface Node {
  type: string;
  value?: string;
  children?: Node[];
}

const REAL = new Set(
  "a abbr b blockquote br code dd del details div dl dt em h1 h2 h3 h4 h5 h6 hr i img ins kbd li mark ol p pre q s samp span strong sub summary sup table tbody td tfoot th thead tr u ul var".split(
    " ",
  ),
);

function isMarkup(html: string): boolean {
  if (html.startsWith("<!--")) return true;
  const name = /^<\/?([A-Za-z][\w.:-]*)/.exec(html)?.[1];
  return !!name && REAL.has(name);
}

function walk(node: Node, keep: (html: string) => boolean, block: boolean) {
  node.children = node.children?.map((child) => {
    if (child.type !== "html") {
      const holdsBlocks = ["blockquote", "list", "listItem", "footnoteDefinition"];
      walk(child, keep, holdsBlocks.includes(child.type));
      return child;
    }
    if (keep(child.value ?? "")) return child;
    const text = { type: "text", value: child.value };
    return block ? { type: "paragraph", children: [text] } : text;
  });
}

export function literalTags({ all = false }: { all?: boolean } = {}) {
  return (tree: Node) => walk(tree, all ? () => false : isMarkup, true);
}
