// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderMarkdownInto } from "./markdown";

function render(source: string): HTMLElement {
  const el = document.createElement("div");
  renderMarkdownInto(el, source);
  return el;
}

describe("renderMarkdownInto", () => {
  it("renders headings, paragraphs, lists and inline emphasis", () => {
    const el = render("# 结论\n\n**关键**风险见 `loop.go`，详见 [文档](https://example.com/x)。\n\n- 第一项\n- 第二项\n\n1. 步骤一\n2. 步骤二");
    expect(el.querySelector("h1")?.textContent).toBe("结论");
    expect(el.querySelectorAll("p")).toHaveLength(1);
    expect(el.querySelector("p strong")?.textContent).toBe("关键");
    expect(el.querySelector("p code")?.textContent).toBe("loop.go");
    expect(el.querySelector("p a")?.getAttribute("href")).toBe("https://example.com/x");
    expect(el.querySelectorAll("ul li")).toHaveLength(2);
    expect(el.querySelectorAll("ol li")).toHaveLength(2);
  });

  it("renders fenced code, blockquotes, rules and tables", () => {
    const el = render("```ts\nconst x = 1;\n```\n\n> 注意\n\n---\n\n| 项 | 值 |\n| --- | --- |\n| A | 1 |");
    expect(el.querySelector("pre code")?.textContent).toBe("const x = 1;");
    expect(el.querySelector("blockquote")?.textContent).toContain("注意");
    expect(el.querySelector("hr")).toBeTruthy();
    expect(el.querySelectorAll("table th")).toHaveLength(2);
    expect(el.querySelectorAll("table td")).toHaveLength(2);
  });

  it("never injects HTML or unsafe link schemes", () => {
    const el = render("<script>alert(1)</script> [点我](javascript:alert(1)) [安全](https://ok.test)");
    expect(el.querySelector("script")).toBeNull();
    expect(el.innerHTML).not.toContain("<script>");
    const links = Array.from(el.querySelectorAll("a"));
    expect(links).toHaveLength(1);
    expect(links[0].getAttribute("href")).toBe("https://ok.test");
    expect(links[0].getAttribute("rel")).toBe("noopener noreferrer");
    expect(el.textContent).toContain("点我");
  });
});
