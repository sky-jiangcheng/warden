/// A small, safe Markdown renderer for assistant answers.
///
/// Warden has no React/marked/DOMPurify stack — it is vanilla TypeScript in a
/// 480px Tauri window — and model output is untrusted. Everything here builds
/// DOM nodes with `textContent` (never `innerHTML`), and link hrefs are checked
/// against an http/https allowlist before they ever reach an <a>.
///
/// Supported: fenced code blocks, ATX headings, bullet/ordered lists,
/// blockquotes, horizontal rules, pipe tables, and inline **bold**, *italic*,
/// ~~strike~~, `code`, [label](url). Plain prose with no Markdown syntax keeps
/// its line breaks and renders as a single paragraph.

const SAFE_URL = /^https?:\/\//i;

function inline(container: HTMLElement, text: string): void {
  // Tokenise inline constructs left-to-right so emphasis and code never
  // swallow each other's delimiters.
  const re = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*\*[^*]+?\*\*)|(\*[^*\n]+\*)|(~~[^~]+~~)|(\[([^\]]+)\]\(([^)\s]+)\))/g;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) container.append(document.createTextNode(text.slice(last, m.index)));
    const token = m[0];
    if (token.startsWith("`")) {
      const code = document.createElement("code");
      code.textContent = token.slice(1, -1);
      container.append(code);
    } else if (token.startsWith("**")) {
      const strong = document.createElement("strong");
      strong.textContent = token.slice(2, -2);
      container.append(strong);
    } else if (token.startsWith("*")) {
      const em = document.createElement("em");
      em.textContent = token.slice(1, -1);
      container.append(em);
    } else if (token.startsWith("~~")) {
      const del = document.createElement("del");
      del.textContent = token.slice(2, -2);
      container.append(del);
    } else {
      const label = m[7] ?? "";
      const href = m[8] ?? "";
      if (SAFE_URL.test(href)) {
        const a = document.createElement("a");
        a.href = href;
        a.target = "_blank";
        a.rel = "noopener noreferrer";
        a.textContent = label;
        container.append(a);
      } else {
        // Unsafe scheme: keep the visible label as plain text, never a link.
        container.append(document.createTextNode(label));
      }
    }
    last = m.index + token.length;
  }
  if (last < text.length) container.append(document.createTextNode(text.slice(last)));
}

function paragraph(container: HTMLElement, text: string): void {
  const p = document.createElement("p");
  const lines = text.split("\n");
  lines.forEach((line, i) => {
    if (i > 0) p.append(document.createElement("br"));
    inline(p, line);
  });
  container.append(p);
}

function isTableDivider(line: string): boolean {
  return /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(line);
}

function splitRow(line: string): string[] {
  return line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map(c => c.trim());
}

function isBlockStart(line: string): boolean {
  return /^\s*```/.test(line)
    || /^\s*#{1,6}\s/.test(line)
    || /^\s*([-*+]|\d+\.)\s/.test(line)
    || /^\s*>\s?/.test(line)
    || /^\s*(-{3,}|\*{3,}|_{3,})\s*$/.test(line)
    || isTableDivider(line);
}

/** Clears `el` and renders `source` as safe Markdown DOM nodes. */
export function renderMarkdownInto(el: HTMLElement, source: string): void {
  el.replaceChildren();
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) { i++; continue; }

    // Fenced code block.
    const fence = line.match(/^\s*```(\w*)\s*$/);
    if (fence) {
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```\s*$/.test(lines[i])) codeLines.push(lines[i++]);
      if (i < lines.length) i++;
      const pre = document.createElement("pre");
      const code = document.createElement("code");
      if (fence[1]) code.dataset.lang = fence[1];
      code.textContent = codeLines.join("\n");
      pre.append(code);
      el.append(pre);
      continue;
    }

    // Horizontal rule.
    if (/^\s*(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
      el.append(document.createElement("hr"));
      i++;
      continue;
    }

    // ATX heading.
    const heading = line.match(/^\s*(#{1,6})\s+(.*)$/);
    if (heading) {
      const level = Math.min(heading[1].length, 4);
      const h = document.createElement(`h${level}`);
      inline(h, heading[2].trim());
      el.append(h);
      i++;
      continue;
    }

    // Pipe table: header row + divider + body rows.
    if (line.includes("|") && i + 1 < lines.length && isTableDivider(lines[i + 1])) {
      const headers = splitRow(line);
      i += 2;
      const table = document.createElement("table");
      const thead = document.createElement("thead");
      const headRow = document.createElement("tr");
      for (const cell of headers) {
        const th = document.createElement("th");
        inline(th, cell);
        headRow.append(th);
      }
      thead.append(headRow);
      table.append(thead);
      const tbody = document.createElement("tbody");
      while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
        const tr = document.createElement("tr");
        for (const cell of splitRow(lines[i])) {
          const td = document.createElement("td");
          inline(td, cell);
          tr.append(td);
        }
        tbody.append(tr);
        i++;
      }
      table.append(tbody);
      el.append(table);
      continue;
    }

    // Blockquote.
    if (/^\s*>\s?/.test(line)) {
      const quoted: string[] = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        quoted.push(lines[i++].replace(/^\s*>\s?/, ""));
      }
      const block = document.createElement("blockquote");
      paragraph(block, quoted.join("\n"));
      el.append(block);
      continue;
    }

    // Lists (bullet or ordered).
    const bullet = line.match(/^\s*[-*+]\s+(.*)$/);
    const ordered = line.match(/^\s*\d+\.\s+(.*)$/);
    if (bullet || ordered) {
      const list = document.createElement(bullet ? "ul" : "ol");
      const itemRe = bullet ? /^\s*[-*+]\s+(.*)$/ : /^\s*\d+\.\s+(.*)$/;
      const contRe = /^\s{2,}\S/;
      while (i < lines.length) {
        const m = lines[i].match(itemRe);
        if (m) {
          const li = document.createElement("li");
          inline(li, m[1]);
          list.append(li);
          i++;
          while (i < lines.length && contRe.test(lines[i])) {
            // Continuation lines stay inside the current item.
            li.append(document.createElement("br"));
            inline(li, lines[i++].trim());
          }
        } else if (contRe.test(lines[i]) && list.lastElementChild) {
          list.lastElementChild.append(document.createElement("br"));
          inline(list.lastElementChild as HTMLElement, lines[i++].trim());
        } else break;
      }
      el.append(list);
      continue;
    }

    // Plain paragraph: gather consecutive lines until the next block construct.
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !isBlockStart(lines[i])) {
      para.push(lines[i++]);
    }
    if (para.length) paragraph(el, para.join("\n"));
    else paragraph(el, lines[i++]);
  }
}
