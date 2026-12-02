import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("vue", async () => {
  const actual = await vi.importActual("vue");
  return {
    ...actual,
    onMounted: (fn) => {
      fn();
    },
  };
});

import { useInstallFlow } from "./useInstallFlow.js";

describe("useInstallFlow", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("loads status on mount", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      }),
    );

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    expect(fetch).toHaveBeenCalledWith("/install/api/status");
    expect(flow.status.value).toEqual({
      available: true,
      wipe_required: false,
    });
    expect(flow.wipeRequired.value).toBe(false);
  });

  it("blocks confirm until database check succeeds", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      }),
    );

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    flow.goDatabase();
    flow.goConfirm();
    expect(flow.step.value).toBe(1);
    expect(flow.error.value).toContain("database");
  });

  it("returns to welcome and clears errors", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      }),
    );

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    flow.goDatabase();
    flow.error.value = "stale";
    flow.goWelcome();
    expect(flow.step.value).toBe(0);
    expect(flow.error.value).toBe("");
  });

  it("blocks complete until database check succeeds", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      }),
    );

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    await flow.complete();
    expect(flow.error.value).toContain("finishing");
    expect(flow.step.value).toBe(0);
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("records check-db HTTP and network failures", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      })
      .mockResolvedValueOnce({
        ok: false,
        statusText: "Bad Request",
        json: async () => ({ message: "invalid dsn" }),
      })
      .mockRejectedValueOnce(new Error("check-db offline"));
    vi.stubGlobal("fetch", fetchMock);

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    await flow.checkDb();
    expect(flow.dbReady.value).toBe(false);
    expect(flow.dbCheck.value).toEqual({
      success: false,
      message: "invalid dsn",
    });
    expect(flow.busy.value).toBe(false);

    await flow.checkDb();
    expect(flow.dbCheck.value).toEqual({
      success: false,
      message: "Error: check-db offline",
    });
    expect(flow.error.value).toContain("check-db offline");
    expect(flow.busy.value).toBe(false);
  });

  it("checks database and advances through confirm to done", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({
          success: true,
          message: "Database connection ok",
        }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({
          admin_prefix: "admin",
          admin_token: "tok",
          database_url:
            "postgres://rustashop:rustashop@127.0.0.1:5432/rustashop",
          env_path: ".env",
          next_step: "mv install install.off",
        }),
      });
    vi.stubGlobal("fetch", fetchMock);

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    flow.goDatabase();
    expect(flow.step.value).toBe(1);

    await flow.checkDb();
    expect(flow.dbReady.value).toBe(true);
    expect(fetchMock).toHaveBeenCalledWith(
      "/install/api/check-db",
      expect.objectContaining({ method: "POST" }),
    );

    flow.goConfirm();
    expect(flow.step.value).toBe(2);

    await flow.complete();
    expect(flow.step.value).toBe(3);
    expect(flow.result.value.admin_prefix).toBe("admin");
    expect(flow.result.value.database_url).toContain("postgres://");
    expect(fetchMock).toHaveBeenCalledWith(
      "/install/api/complete",
      expect.objectContaining({ method: "POST" }),
    );
  });

  it("blocks complete when wipe is required and not confirmed", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ available: true, wipe_required: true }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ success: true, message: "ok" }),
      });
    vi.stubGlobal("fetch", fetchMock);

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    await flow.checkDb();
    await flow.complete();
    expect(flow.error.value).toContain("wipe");
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("records loadStatus fetch failures", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("status down")));

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    expect(flow.error.value).toContain("status down");
    expect(flow.status.value).toBeNull();
  });

  it("surfaces check-db and complete errors", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ available: true, wipe_required: false }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ success: false, message: "refused" }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: async () => ({ success: true, message: "ok" }),
      })
      .mockResolvedValueOnce({
        ok: false,
        statusText: "Conflict",
        json: async () => ({ message: "wipe required" }),
      })
      .mockRejectedValueOnce(new Error("network boom"));
    vi.stubGlobal("fetch", fetchMock);

    const flow = useInstallFlow();
    await Promise.resolve();
    await Promise.resolve();

    await flow.checkDb();
    expect(flow.dbReady.value).toBe(false);
    expect(flow.error.value).toBe("refused");

    await flow.checkDb();
    expect(flow.dbReady.value).toBe(true);

    await flow.complete();
    expect(flow.error.value).toBe("wipe required");
    expect(flow.busy.value).toBe(false);

    await flow.complete();
    expect(flow.error.value).toContain("network boom");
    expect(flow.busy.value).toBe(false);
  });
});
