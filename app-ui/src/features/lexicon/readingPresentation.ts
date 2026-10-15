import { unified } from "unified";
import remarkParse from "remark-parse";
import { visit } from "unist-util-visit";

const parser = unified().use(remarkParse);

/** Render stored provenance as text, including excerpts clipped inside an emphasis span. */
export function readingPlainText(source: string): string {
  let text = source.trim();
  for (const marker of ["**", "__"]) {
    if (text.startsWith(marker) && text.indexOf(marker, marker.length) < 0) text += marker;
  }
  const parts: string[] = [];
  visit(parser.parse(text), (node) => {
    if (node.type === "text" || node.type === "inlineCode") parts.push(node.value);
    if (node.type === "break") parts.push("\n");
    if (node.type === "image") parts.push(node.alt ?? "");
  });
  return parts.join("");
}

export function readingSourceTitle(title: string, heading: string): string {
  const filename = title.replace(/\.md$/iu, "");
  const comparable = (value: string) => value.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  return heading && comparable(heading) !== comparable(filename)
    ? `${readingPlainText(filename)} · ${readingPlainText(heading)}`
    : readingPlainText(heading || filename);
}
