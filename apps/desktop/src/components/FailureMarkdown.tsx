import { openUrl } from "@tauri-apps/plugin-opener";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

type Props = { source: string };

export function FailureMarkdown({ source }: Props) {
  return (
    <div className="failure-markdown text-sm leading-6 text-fg">
      <Markdown
        remarkPlugins={[remarkGfm]}
        skipHtml
        components={{
          a: ({ href, children }) => {
            const target = href ?? "";
            const external =
              target.startsWith("https://") ||
              target.startsWith("http://");
            if (!external) return <span>{children}</span>;
            return (
              <a
                href={href}
                onClick={(event) => {
                  event.preventDefault();
                  void openUrl(target);
                }}
                className="text-live underline underline-offset-2"
              >
                {children}
              </a>
            );
          },
          img: () => null,
          input: (props) => (
            <input {...props} disabled aria-readonly="true" />
          ),
          table: ({ children }) => (
            <div className="my-3 overflow-x-auto">
              <table className="w-full border-collapse text-left text-xs">
                {children}
              </table>
            </div>
          ),
          th: ({ children }) => (
            <th className="border border-border bg-panel px-2 py-1.5 font-semibold">
              {children}
            </th>
          ),
          td: ({ children }) => (
            <td className="border border-border px-2 py-1.5">{children}</td>
          ),
          code: ({ children }) => (
            <code className="rounded bg-control px-1 py-0.5 font-mono text-[0.9em]">
              {children}
            </code>
          ),
          blockquote: ({ children }) => (
            <blockquote className="my-3 border-l-2 border-border-strong pl-3 text-muted-foreground">
              {children}
            </blockquote>
          ),
        }}
      >
        {source}
      </Markdown>
    </div>
  );
}
