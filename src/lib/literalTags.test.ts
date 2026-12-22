import { describe, expect, it } from "vitest";
import { literalTags, type Node } from "./literalTags";

const html = (value: string) => ({ type: "html", value });
const text = (value: string) => ({ type: "text", value });
const para = (...children: Node[]) => ({ type: "paragraph", children });
const root = (...children: Node[]) => ({ type: "root", children });

describe("literalTags", () => {
  it("keeps type names and components readable", () => {
    const tree = root(para(text("Vec"), html("<String>"), text(" and "), html("<Button />")));
    literalTags()(tree);
    expect(tree).toEqual(
      root(para(text("Vec"), text("<String>"), text(" and "), text("<Button />"))),
    );
  });

  it("leaves real markup alone in replies", () => {
    const tree = root(html("<details>"), para(text("a"), html("<br>"), text("b")));
    literalTags()(tree);
    expect(tree).toEqual(root(html("<details>"), para(text("a"), html("<br>"), text("b"))));
  });

  it("shows every tag the user typed", () => {
    const tree = root(html("<div>\nhi\n</div>"), para(html("<br>")));
    literalTags({ all: true })(tree);
    expect(tree).toEqual(root(para(text("<div>\nhi\n</div>")), para(text("<br>"))));
  });

  it("reaches into lists", () => {
    const tree = root({ type: "list", children: [{ type: "listItem", children: [html("<T>")] }] });
    literalTags()(tree);
    expect(tree).toEqual(
      root({ type: "list", children: [{ type: "listItem", children: [para(text("<T>"))] }] }),
    );
  });
});
