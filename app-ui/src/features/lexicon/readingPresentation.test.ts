import { expect, it } from "vitest";
import { readingPlainText, readingSourceTitle } from "./readingPresentation";

it("renders clipped source Markdown without changing stored text", () => {
  expect(readingPlainText("**Ultimately, growth matters.")).toBe("Ultimately, growth matters.");
  expect(readingPlainText("A **growth** [model](https://example.org).")).toBe("A growth model.");
  expect(readingSourceTitle("China's Property Market.md", "China's Property Market")).toBe("China's Property Market");
});
