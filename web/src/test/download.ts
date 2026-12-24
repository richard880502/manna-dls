import { onTestFinished, vi } from "vitest";

/**
 * jsdom has no object URLs, so saving a file is stubbed out: `url` is what the blob gets, and the
 * link is not really clicked. Everything is put back when the test ends.
 */
export function stubDownload(url: string) {
  const createObjectURL = vi.fn<(blob: Blob) => string>(() => url);
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
  const [originalCreate, originalRevoke] = [URL.createObjectURL, URL.revokeObjectURL];
  URL.createObjectURL = createObjectURL;
  URL.revokeObjectURL = vi.fn();
  onTestFinished(() => {
    URL.createObjectURL = originalCreate;
    URL.revokeObjectURL = originalRevoke;
    click.mockRestore();
  });
  return { createObjectURL, click };
}
