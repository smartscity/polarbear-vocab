// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { ImportReadingWords } from "./ImportReadingWords";

const api = vi.hoisted(() => ({ open: vi.fn(), invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: api.open }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: api.invoke }));
vi.mock("../../lib/i18n", () => ({ useI18n: () => ({ t: (key: string) => key }) }));
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
const host = document.createElement("div");
document.body.append(host);
let root = createRoot(host);
afterEach(async () => { await act(async () => root.unmount()); root = createRoot(host); vi.resetAllMocks(); });

it("imports the selected offline file and refreshes the existing notebook", async () => {
  const refresh = vi.fn().mockResolvedValue(undefined);
  api.open.mockResolvedValue("file:///reading.json"); api.invoke.mockResolvedValue(3);
  await act(async () => root.render(<ImportReadingWords onImported={refresh} />));
  await act(async () => host.querySelector("button")!.click());
  expect(api.invoke).toHaveBeenCalledWith("import_reading_words", { path: "file:///reading.json" });
  expect(refresh).toHaveBeenCalledOnce();
  expect(host.querySelector('[role="status"]')?.textContent).toBe("reading.importedWords");
});

it("does not import on cancellation and reports failed writes without claiming success", async () => {
  const refresh = vi.fn();
  api.open.mockResolvedValue(null);
  await act(async () => root.render(<ImportReadingWords onImported={refresh} />));
  await act(async () => host.querySelector("button")!.click());
  expect(api.invoke).not.toHaveBeenCalled();
  api.open.mockResolvedValue("/reading.json"); api.invoke.mockRejectedValue("disk full");
  await act(async () => host.querySelector("button")!.click());
  expect(host.querySelector('[role="alert"]')?.textContent).toBe("reading.importFailed");
  expect(host.querySelector('[role="status"]')).toBeNull();
  expect(refresh).not.toHaveBeenCalled();
});
