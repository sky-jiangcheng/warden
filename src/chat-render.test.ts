import { describe, expect, it } from "vitest";

// Same dynamic-import trick as pet-markup.test.ts: Warden's tsconfig has no
// @types/node, so a literal `node:fs` import fails `tsc`, while a dynamic
// import with @vite-ignore keeps both `npm run build` and vitest happy.
const fsName = "node:" + "fs";
const pathName = "node:" + "path";
const procName = "node:" + "process";

interface NodeFs {
  readFileSync(p: string, enc: string): string;
}
interface NodePath {
  resolve(...p: string[]): string;
}
interface NodeProcess {
  cwd(): string;
}

async function read(rel: string): Promise<string> {
  const fs = (await import(/* @vite-ignore */ fsName)) as unknown as NodeFs;
  const path = (await import(/* @vite-ignore */ pathName)) as unknown as NodePath;
  const proc = (await import(/* @vite-ignore */ procName)) as unknown as NodeProcess;
  return fs.readFileSync(path.resolve(proc.cwd(), rel), "utf8");
}

describe("chat process rendering — no Details disclosure", () => {
  it("renders thinking and tool calls inline instead of <details>", async () => {
    const chat = await read("src/chat.ts");
    const css = await read("src/styles.css");
    // The browser's default <details> summary reads "Details" in English,
    // which is meaningless in a Chinese chat. Content and process rows must
    // be shown directly in the answer stream.
    expect(chat).not.toContain('createElement("details")');
    expect(chat).not.toContain("chat__msg__think");
    expect(css).not.toContain("chat__msg__think");
    expect(css).not.toContain(".tool-panel");
    expect(chat).toContain("tool-step");
    expect(chat).toContain("think-note");
  });
});
