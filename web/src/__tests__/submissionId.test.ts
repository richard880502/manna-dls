import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { del, post, request } from "../api/http";

const fetchMock = vi.fn<(url: string, init: RequestInit) => Promise<Response>>();

function answer(status = 200, text: () => Promise<string> = async () => "{}"): Response {
  return { ok: status < 400, status, headers: new Headers(), text } as unknown as Response;
}

/** The id each request so far carried, in the order they were sent. */
function sentIds(): (string | undefined)[] {
  return fetchMock.mock.calls.map(([, init]) => (init.headers as Record<string, string>)["Idempotency-Key"]);
}

const offline = () => fetchMock.mockRejectedValueOnce(new TypeError("offline"));

// The unanswered submissions outlive a test, so every test uses its own path.
describe("submission id", () => {
  beforeEach(() => {
    fetchMock.mockReset();
    fetchMock.mockImplementation(async () => answer());
    vi.stubGlobal("fetch", fetchMock);
  });
  afterEach(() => vi.unstubAllGlobals());

  it("gives every answered submission a new id", async () => {
    await post("/answered", { name: "a" });
    await post("/answered", { name: "a" });
    const [first, second] = sentIds();
    expect(first).toMatch(/^[0-9a-f]{32}$/);
    expect(second).toMatch(/^[0-9a-f]{32}$/);
    expect(second).not.toBe(first);
  });

  it("repeats the id after a network error until an answer arrives", async () => {
    offline();
    await expect(post("/lost", { name: "a" })).rejects.toMatchObject({ status: 0 });
    await post("/lost", { name: "b" });
    await post("/lost", { name: "a" });
    await post("/lost", { name: "a" });
    const [lost, other, again, next] = sentIds();
    expect(other).not.toBe(lost);
    expect(again).toBe(lost);
    expect(next).not.toBe(lost);
  });

  it("keeps the id after a server error but not after a refusal", async () => {
    fetchMock.mockResolvedValueOnce(answer(502));
    await expect(post("/gateway")).rejects.toMatchObject({ status: 502 });
    fetchMock.mockResolvedValueOnce(answer(400));
    await expect(post("/gateway")).rejects.toMatchObject({ status: 400 });
    await post("/gateway");
    const [failed, refused, next] = sentIds();
    expect(refused).toBe(failed);
    expect(next).not.toBe(refused);
  });

  it("treats an answer cut off half way as a network error", async () => {
    fetchMock.mockResolvedValueOnce(answer(200, () => Promise.reject(new TypeError("cut off"))));
    await expect(post("/cut")).rejects.toMatchObject({ name: "ApiError", status: 0 });
    await post("/cut");
    const [first, second] = sentIds();
    expect(second).toBe(first);
  });

  it("shares the id between identical submissions in flight", async () => {
    await Promise.all([post("/twice"), post("/twice")]);
    const [first, second] = sentIds();
    expect(second).toBe(first);
  });

  it("knows a file upload by its fields and the file's details", async () => {
    const upload = (file: File) => {
      const form = new FormData();
      form.append("title", "Unit 1");
      form.append("file", file);
      return request("POST", "/upload", { form });
    };
    const file = new File(["abc"], "a.txt", { type: "text/plain", lastModified: 1 });
    offline();
    await expect(upload(file)).rejects.toMatchObject({ status: 0 });
    offline();
    await expect(upload(new File(["abcd"], "b.txt", { type: "text/plain", lastModified: 1 }))).rejects.toThrow();
    await upload(file);
    const [first, other, again] = sentIds();
    expect(other).not.toBe(first);
    expect(again).toBe(first);
  });

  it("starts over after something is deleted", async () => {
    offline();
    await expect(post("/deleted")).rejects.toThrow();
    await del("/deleted/1");
    await post("/deleted");
    const [first, , second] = sentIds();
    expect(second).not.toBe(first);
  });

  it("sends no id without the teacher's session or for other methods", async () => {
    await request("POST", "/none", { json: {}, token: null });
    await request("GET", "/none");
    await request("PUT", "/none", { json: {} });
    expect(sentIds()).toEqual([undefined, undefined, undefined]);
  });
});
