import type { ReactNode } from "react";

/**
 * Safely renders inline Markdown (`**bold**`, `` `code` ``, and newlines)
 * as plain React nodes without `dangerouslySetInnerHTML`.
 */
export function InlineMarkdown({ text, className = "" }: { text: string; className?: string }) {
  const lines = text.split("\n");
  return (
    <span className={className}>
      {lines.map((line, lineIdx) => (
        <span key={lineIdx}>
          {renderLine(line, lineIdx)}
          {lineIdx < lines.length - 1 && <br />}
        </span>
      ))}
    </span>
  );
}

const TOKEN_RE = /(\*\*[^*]+\*\*|`[^`]+`)/g;

function renderLine(line: string, lineIdx: number): ReactNode[] {
  const parts = line.split(TOKEN_RE);
  return parts.map((part, idx) => {
    const key = `${lineIdx}-${idx}`;
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong key={key} className="font-semibold" style={{ color: "var(--text-high)" }}>
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      return (
        <code
          key={key}
          className="font-mono-code rounded-[4px] border px-1 py-0 text-[0.9em]"
          style={{
            backgroundColor: "var(--surface-s2)",
            borderColor: "var(--outline-low)",
            color: "var(--text-high)",
          }}
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    return <span key={key}>{part}</span>;
  });
}
