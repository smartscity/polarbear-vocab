// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { ReadingSources } from "./ReadingSources";

const api = vi.hoisted(() => ({
  listReadingSources: vi.fn(), lookupReadingWord: vi.fn(),
  resolveReadingSource: vi.fn(), openReadingSource: vi.fn(),
}));
vi.mock("./readingCommands", () => api);
vi.mock("../../lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key }) }));

const host = document.createElement("div");
document.body.append(host);
let root = createRoot(host);
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
afterEach(async () => {
  await act(async () => root.unmount());
  root = createRoot(host);
  vi.resetAllMocks();
});

it("resolves a pending capture without submitting another lookup", async () => {
  api.listReadingSources.mockResolvedValue([{ id: "capture", capture: {
    selectedText: "banks", sentence: "Along the banks.", title: "Reading", heading: "",
    senseUid: null, filePath: null,
  } }]);
  api.lookupReadingWord.mockResolvedValue([{ senseUid: "bank-river", lemma: "bank", partOfSpeech: "noun", zhGloss: "river edge" }]);
  api.resolveReadingSource.mockResolvedValue(undefined);
  await act(async () => root.render(<ReadingSources />));
  await act(async () => {
    host.querySelector("details")!.open = true;
    host.querySelector("details")!.dispatchEvent(new Event("toggle"));
  });
  await act(async () => host.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  const choice = [...host.querySelectorAll("button")].find((button) => button.textContent?.includes("river edge"))!;
  expect(choice.type).toBe("button");
  await act(async () => choice.click());
  expect(api.resolveReadingSource).toHaveBeenCalledWith("capture", "bank-river");
  expect(api.lookupReadingWord).toHaveBeenCalledTimes(1);
});

it("shows a retryable source loading failure", async () => {
  api.listReadingSources.mockRejectedValue(new Error("unavailable"));
  await act(async () => root.render(<ReadingSources senseUid="bank" />));
  await act(async () => {
    host.querySelector("details")!.open = true;
    host.querySelector("details")!.dispatchEvent(new Event("toggle"));
  });
  expect(host.querySelector('[role="alert"]')?.textContent).toBe("reading.failed");
  expect(host.textContent).toContain("reading.refresh");
});
