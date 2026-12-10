import type { ReactNode } from "react";

interface MarkdownTextProps {
  content: string;
  isStreaming?: boolean;
}

type Block =
  | { type: "code"; lang: string; content: string }
  | { type: "heading"; level: number; text: string }
  | { type: "quote"; lines: string[] }
  | { type: "ul"; items: string[] }
  | { type: "ol"; items: string[] }
  | { type: "phonetic"; text: string }
  | { type: "paragraph"; lines: string[] };

const PHONETIC_LINE_RE =
  /^(?:(?:US|UK|美|英|IPA)\s*[:：]?\s*)?(?:\/[^/\n]{2,48}\/|\[[^\]\n]{2,48}\])(?:\s*[·|/;,]?\s*(?:(?:US|UK|美|英)\s*[:：]?\s*)?(?:\/[^/\n]{2,48}\/|\[[^\]\n]{2,48}\]))*(?:\s*[·|]\s*.*)?$/u;

const POS_PREFIX_RE =
  /^(?:\*{1,2})?(n\.|v\.|vt\.|vi\.|adj\.|adv\.|prep\.|conj\.|pron\.|interj\.|art\.|num\.|aux\.|abbr\.|phr\.)(?:\*{1,2})?\s+(.+)$/i;

const IPA_NON_ASCII_RE = /[ˈˌːˑəɪʊɔɑæɛɜɒʌθðʃʒŋɾɫɹɻʔ]/u;

function stripOuterBackticks(s: string): string {
  if (s.length >= 4 && s.startsWith("`") && s.endsWith("`") && !s.slice(1, -1).includes("`")) {
    return s.slice(1, -1).trim();
  }
  return s;
}

function isLikelyPhoneticLine(trimmed: string): boolean {
  const candidate = stripOuterBackticks(trimmed);
  if (candidate.includes("://") || candidate.length > 96) return false;
  return PHONETIC_LINE_RE.test(candidate);
}

function parseBlocks(raw: string): Block[] {
  const lines = raw.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (trimmed === "") {
      i += 1;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length && lines[i].trim().startsWith("```")) {
        i += 1;
      }
      blocks.push({ type: "code", lang, content: codeLines.join("\n") });
      continue;
    }

    // Heading (#, ##, ###)
    const headingMatch = /^(#{1,3})\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      blocks.push({
        type: "heading",
        level: headingMatch[1].length,
        text: headingMatch[2],
      });
      i += 1;
      continue;
    }

    // Blockquote
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i += 1;
      }
      blocks.push({ type: "quote", lines: quoteLines });
      continue;
    }

    // Unordered list
    if (/^[-*•]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*•]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*•]\s+/, ""));
        i += 1;
      }
      blocks.push({ type: "ul", items });
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
        i += 1;
      }
      blocks.push({ type: "ol", items });
      continue;
    }

    // Dedicated phonetic transcription line
    if (isLikelyPhoneticLine(trimmed)) {
      blocks.push({ type: "phonetic", text: stripOuterBackticks(trimmed) });
      i += 1;
      continue;
    }

    // Paragraph (groups consecutive plain lines)
    const paraLines: string[] = [line];
    i += 1;
    while (i < lines.length) {
      const next = lines[i];
      const nextTrim = next.trim();
      if (
        nextTrim === "" ||
        nextTrim.startsWith("```") ||
        /^#{1,3}\s+/.test(nextTrim) ||
        nextTrim.startsWith(">") ||
        /^[-*•]\s+/.test(nextTrim) ||
        /^\d+\.\s+/.test(nextTrim) ||
        isLikelyPhoneticLine(nextTrim)
      ) {
        break;
      }
      paraLines.push(next);
      i += 1;
    }
    blocks.push({ type: "paragraph", lines: paraLines });
  }

  return blocks;
}

function renderInline(text: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  let cursor = 0;
  let tokenIdx = 0;

  // Highlight part-of-speech prefix cleanly (e.g., "adj. 短暂的")
  const posMatch = POS_PREFIX_RE.exec(text);
  let remainingText = text;
  if (posMatch) {
    nodes.push(
      <span
        key={`${keyPrefix}-pos`}
        className="mr-1.5 inline-block rounded-[4px] bg-[var(--accent-soft)] px-1.5 py-[0.5px] font-mono text-[11.5px] font-medium text-[var(--accent)]"
      >
        {posMatch[1]}
      </span>
    );
    remainingText = posMatch[2];
  }

  const len = remainingText.length;

  const pushPlain = (segment: string) => {
    if (!segment) return;
    nodes.push(segment);
  };

  while (cursor < len) {
    const ch = remainingText[cursor];

    // Inline code: `code`
    if (ch === "`") {
      const end = remainingText.indexOf("`", cursor + 1);
      if (end > cursor + 1) {
        const code = remainingText.slice(cursor + 1, end);
        nodes.push(
          <code
            key={`${keyPrefix}-c-${tokenIdx++}`}
            className="rounded-[4px] border border-[var(--border-hairline)] bg-[var(--code-bg)] px-1.5 py-[0.5px] font-mono text-[0.86em] text-[var(--ink-primary)]"
          >
            {code}
          </code>
        );
        cursor = end + 1;
        continue;
      }
    }

    // Bold: **text**
    if (ch === "*" && remainingText[cursor + 1] === "*") {
      const end = remainingText.indexOf("**", cursor + 2);
      if (end > cursor + 2) {
        const inner = remainingText.slice(cursor + 2, end);
        nodes.push(
          <strong
            key={`${keyPrefix}-b-${tokenIdx++}`}
            className="font-semibold text-[var(--ink-primary)]"
          >
            {renderInline(inner, `${keyPrefix}-b-${tokenIdx}`)}
          </strong>
        );
        cursor = end + 2;
        continue;
      }
    }

    // Italic: *text* (only when tight around content)
    if (
      ch === "*" &&
      remainingText[cursor + 1] !== "*" &&
      remainingText[cursor + 1] !== " " &&
      remainingText[cursor + 1] !== undefined
    ) {
      const end = remainingText.indexOf("*", cursor + 1);
      if (end > cursor + 1 && remainingText[end - 1] !== " ") {
        const inner = remainingText.slice(cursor + 1, end);
        nodes.push(
          <em
            key={`${keyPrefix}-i-${tokenIdx++}`}
            className="italic text-[var(--ink-primary)]"
          >
            {inner}
          </em>
        );
        cursor = end + 1;
        continue;
      }
    }

    // Inline IPA phonetic: /ɪˈfem.ər.əl/
    if (
      ch === "/" &&
      remainingText[cursor + 1] !== "/" &&
      (cursor === 0 || /[\s([（·：:]/.test(remainingText[cursor - 1]))
    ) {
      const end = remainingText.indexOf("/", cursor + 1);
      if (end > cursor + 2 && end - cursor <= 48) {
        const candidate = remainingText.slice(cursor + 1, end);
        const looksLikeIpa =
          !candidate.includes("http") &&
          !candidate.includes("  ") &&
          (IPA_NON_ASCII_RE.test(candidate) ||
            (/^[a-zA-Z.'\-\s]+$/.test(candidate) &&
              /(?:US|UK|美|英|\*\*)\s*$/.test(remainingText.slice(0, cursor))));
        if (looksLikeIpa) {
          nodes.push(
            <span
              key={`${keyPrefix}-ipa-${tokenIdx++}`}
              className="mx-0.5 inline-block rounded-[4px] bg-[var(--bg-well)] px-1.5 py-[0.5px] font-mono text-[12px] text-[var(--ink-secondary)]"
            >
              /{candidate}/
            </span>
          );
          cursor = end + 1;
          continue;
        }
      }
    }

    // Consume until next special token start
    let next = cursor + 1;
    while (
      next < len &&
      remainingText[next] !== "`" &&
      remainingText[next] !== "*" &&
      remainingText[next] !== "/"
    ) {
      next += 1;
    }
    pushPlain(remainingText.slice(cursor, next));
    cursor = next;
  }

  return nodes;
}

export function MarkdownText({ content, isStreaming = false }: MarkdownTextProps) {
  const trimmed = content.trim();

  if (!trimmed) {
    if (!isStreaming) return null;
    return (
      <div className="flex items-center gap-1 text-[13.5px] text-[var(--ink-secondary)]">
        <span>正在响应</span>
        <span className="gloss-caret" aria-hidden="true" />
      </div>
    );
  }

  const blocks = parseBlocks(content);
  const lastIndex = blocks.length - 1;
  const caret = isStreaming ? (
    <span className="gloss-caret" aria-hidden="true" />
  ) : null;

  return (
    <div className="flex flex-col gap-2.5 text-[13.5px] leading-[1.76] tracking-[0.006em] text-[var(--ink-primary)] break-words">
      {blocks.map((block, idx) => {
        const isLast = idx === lastIndex;
        const blockKey = `blk-${idx}`;

        switch (block.type) {
          case "code":
            return (
              <pre
                key={blockKey}
                className="gloss-scroll overflow-x-auto rounded-[8px] border border-[var(--border-hairline)] bg-[var(--code-bg)] px-3 py-2 font-mono text-[12px] leading-[1.58] text-[var(--ink-primary)]"
              >
                <code>
                  {block.content}
                  {isLast && caret}
                </code>
              </pre>
            );

          case "heading":
            return (
              <div
                key={blockKey}
                className="pt-0.5 font-semibold tracking-[-0.01em] text-[var(--ink-primary)]"
                style={{ fontSize: block.level === 1 ? "14.5px" : "14px" }}
              >
                {renderInline(block.text, blockKey)}
                {isLast && caret}
              </div>
            );

          case "phonetic":
            return (
              <div
                key={blockKey}
                className="inline-flex flex-wrap items-center gap-1.5 rounded-[6px] border border-[var(--border-hairline)] bg-[var(--bg-well)] px-2 py-0.5 font-mono text-[12px] leading-[1.5] text-[var(--ink-secondary)]"
              >
                <span>{block.text}</span>
                {isLast && caret}
              </div>
            );

          case "quote":
            return (
              <blockquote
                key={blockKey}
                className="flex flex-col gap-1.5 rounded-r-[6px] border-l-2 border-[var(--accent-border)] bg-[var(--bg-well)]/45 py-1.5 pr-2.5 pl-3 text-[13px] leading-[1.68] text-[var(--ink-secondary)]"
              >
                {block.lines.map((line, lIdx) => (
                  <p key={`${blockKey}-q-${lIdx}`} className="m-0">
                    {renderInline(line, `${blockKey}-q-${lIdx}`)}
                    {isLast && lIdx === block.lines.length - 1 && caret}
                  </p>
                ))}
              </blockquote>
            );

          case "ul":
            return (
              <ul key={blockKey} className="m-0 flex list-none flex-col gap-1.5 pl-0.5">
                {block.items.map((item, iIdx) => (
                  <li
                    key={`${blockKey}-ul-${iIdx}`}
                    className="relative pl-3.5 text-[13.5px] leading-[1.72]"
                  >
                    <span
                      aria-hidden="true"
                      className="absolute left-0 top-[0.74em] h-[4px] w-[4px] rounded-full bg-[var(--accent)] opacity-80"
                    />
                    {renderInline(item, `${blockKey}-ul-${iIdx}`)}
                    {isLast && iIdx === block.items.length - 1 && caret}
                  </li>
                ))}
              </ul>
            );

          case "ol":
            return (
              <ol key={blockKey} className="m-0 flex list-none flex-col gap-1.5 pl-0.5">
                {block.items.map((item, iIdx) => (
                  <li
                    key={`${blockKey}-ol-${iIdx}`}
                    className="relative pl-5 text-[13.5px] leading-[1.72]"
                  >
                    <span className="gloss-tabular absolute left-0 top-[1px] font-mono text-[11.5px] text-[var(--ink-secondary)]">
                      {iIdx + 1}.
                    </span>
                    {renderInline(item, `${blockKey}-ol-${iIdx}`)}
                    {isLast && iIdx === block.items.length - 1 && caret}
                  </li>
                ))}
              </ol>
            );

          case "paragraph":
            return (
              <div key={blockKey} className="flex flex-col gap-1.5">
                {block.lines.map((line, lIdx) => (
                  <p
                    key={`${blockKey}-p-${lIdx}`}
                    className="m-0 whitespace-pre-wrap"
                  >
                    {renderInline(line, `${blockKey}-p-${lIdx}`)}
                    {isLast && lIdx === block.lines.length - 1 && caret}
                  </p>
                ))}
              </div>
            );
        }
      })}
    </div>
  );
}
