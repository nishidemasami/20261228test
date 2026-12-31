import hljs from "highlight.js/lib/common";

export function Painting({ code, theme }: { code: string; theme: string }) {
  return (
    <pre className={theme}>
      <code
        dangerouslySetInnerHTML={{ __html: hljs.highlightAuto(code).value }}
      />
    </pre>
  );
}
