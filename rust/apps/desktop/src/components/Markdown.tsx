import ReactMarkdown from "react-markdown";

/** Markdown from the pipeline. Raw HTML is not rendered. */
export function Markdown({ text, className = "prose-essay" }: { text: string; className?: string }) {
  return (
    <div className={className}>
      <ReactMarkdown skipHtml>{text}</ReactMarkdown>
    </div>
  );
}
