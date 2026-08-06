import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  afterAll,
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from "vitest";

import type { AgentPlatform, PlatformDirectory } from "../contracts";
import { inventoryScanSchema, projectContextSchema } from "../contracts";
import { IpcError } from "../lib/ipc/client";
import { App } from "./App";
import { ThemeProvider } from "./providers/ThemeProvider";

// Mock function constants avoid unbound-method references to appIpc members.
const ipcMocks = vi.hoisted(() => ({
  scanInstalledAgents: vi.fn(),
  importAgentForEditing: vi.fn(),
  getProjectContext: vi.fn(),
  chooseProjectRoot: vi.fn(),
  setProjectRoot: vi.fn(),
  clearProjectRoot: vi.fn(),
  getPlatformDirectories: vi.fn(),
  listTemplates: vi.fn(),
}));

vi.mock("../lib/ipc/client", async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return { ...actual, appIpc: ipcMocks };
});

// jsdom has no Tauri runtime; a resolved unlisten keeps useInventoryEvents
// inert without touching window.__TAURI_INTERNALS__.
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

function directory(
  platform: AgentPlatform,
  platformDetected: boolean,
): PlatformDirectory {
  return {
    platform,
    scope: "personal",
    absolutePath: `/Users/tester/.${platform}/agents`,
    source: "default",
    availability: platformDetected ? "ready" : "missing",
    platformDetected,
    canRead: platformDetected,
    canWrite: platformDetected,
  };
}

const scan = inventoryScanSchema.parse({
  inventoryRevision: "rev-1",
  directories: [
    directory("claude", true),
    directory("codex", true),
    directory("cursor", false),
  ],
  groups: [],
});

const noProject = projectContextSchema.parse({
  currentProjectRoot: null,
  recentProjectRoots: [],
});

const twoRecentProjects = projectContextSchema.parse({
  currentProjectRoot: "/Users/tester/work/alpha",
  recentProjectRoots: ["/Users/tester/work/alpha", "/Users/tester/work/beta"],
});

/** The backend reports picker dismissal as a typed code, not a message. */
const pickerCancelled = new IpcError({
  code: "settings.dialog_cancelled",
  message: "未选择目录。",
  operationId: "op-cancel",
  fieldErrors: [],
  recovery: null,
});

function renderApp() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <ThemeProvider>
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>
    </ThemeProvider>,
  );
}

function refreshIcon(button: HTMLElement): SVGElement {
  const icon = button.querySelector("svg");
  if (!icon) {
    throw new Error("refresh button is missing its icon");
  }
  return icon;
}

/**
 * The whole suite runs on fake timers so the 700ms minimum spin window and
 * the 2s toast dismissal are deterministic. React Query propagates results
 * through 0ms timeouts, so flushing a few fake milliseconds inside act() is
 * what lets query state (and therefore the button) settle.
 */
function setupUser() {
  vi.useFakeTimers();
  return userEvent.setup({
    advanceTimers: async (delay) => {
      await vi.advanceTimersByTimeAsync(delay);
    },
  });
}

async function settle(ms = 50) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

/** Renders the app and waits out the initial inventory load. */
async function renderAndSettle(): Promise<HTMLElement> {
  renderApp();
  await settle();
  const refresh = screen.getByRole("button", { name: "刷新" });
  expect(refresh).toBeEnabled();
  return refresh;
}

beforeAll(() => {
  // ThemeProvider probes prefers-color-scheme; jsdom has no matchMedia.
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
  // RTL v16 drains its async wrapper with a 0ms timeout and only advances
  // fake timers through a `jest` global (jestFakeTimersAreEnabled in RTL's
  // pure.js); vitest defines no `jest`, so without this stub every
  // user-event call hangs forever while vi.useFakeTimers is active. The
  // stub is inert under real timers (the detection also requires the faked
  // setTimeout's `clock` marker).
  vi.stubGlobal("jest", {
    advanceTimersByTime: (ms: number) => vi.advanceTimersByTime(ms),
  });
});

afterAll(() => {
  vi.unstubAllGlobals();
});

afterEach(() => {
  vi.useRealTimers();
  vi.clearAllMocks();
  window.localStorage.clear();
});

// Every home render mounts the project switcher, so its context query needs
// a baseline; individual tests override with richer contexts.
beforeEach(() => {
  ipcMocks.getProjectContext.mockResolvedValue(noProject);
  ipcMocks.getPlatformDirectories.mockResolvedValue([]);
});

describe("App refresh feedback", () => {
  it("keeps the refresh disabled for the minimum spin window even when the refetch settles instantly", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);

    const refresh = await renderAndSettle();

    await user.click(refresh);
    // The mocked refetch resolves in microtasks, far inside the 700ms
    // minimum window: the spin must still be running ~50ms in.
    await settle(50);
    expect(ipcMocks.scanInstalledAgents).toHaveBeenCalledTimes(2);
    expect(refresh).toBeDisabled();
    expect(refreshIcon(refresh)).toHaveClass("animate-spin");

    // ~550ms after the click: still inside the minimum window.
    await settle(500);
    expect(refresh).toBeDisabled();

    // ~950ms after the click: the window has elapsed.
    await settle(400);
    expect(refresh).toBeEnabled();
    expect(refreshIcon(refresh)).not.toHaveClass("animate-spin");
  });

  it("keeps spinning past the minimum window while the refetch is still in flight", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);

    const refresh = await renderAndSettle();

    // Hold the click-triggered refetch open beyond the minimum window.
    let resolveRefetch: (value: typeof scan) => void = () => undefined;
    ipcMocks.scanInstalledAgents.mockReturnValueOnce(
      new Promise<typeof scan>((resolve) => {
        resolveRefetch = resolve;
      }),
    );

    await user.click(refresh);
    await settle(900);
    expect(refresh).toBeDisabled();
    expect(refreshIcon(refresh)).toHaveClass("animate-spin");

    resolveRefetch(scan);
    await settle(50);
    expect(refresh).toBeEnabled();
    expect(refreshIcon(refresh)).not.toHaveClass("animate-spin");
    expect(screen.getByRole("status")).toHaveTextContent("已刷新");
  });

  it("shows 已刷新 once the refresh settles and auto-dismisses it after ~2s", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);

    const refresh = await renderAndSettle();
    // The toast pill stays mounted for its transitions but must be out of
    // the accessibility tree until a refresh actually settles.
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    await user.click(refresh);
    await settle(50);
    expect(screen.getByRole("status")).toHaveTextContent("已刷新");

    await settle(2100);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("shows 刷新失败 when the refetch rejects", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);

    const refresh = await renderAndSettle();

    ipcMocks.scanInstalledAgents.mockRejectedValueOnce(
      new Error("scan failed"),
    );
    await user.click(refresh);
    await settle(50);
    expect(screen.getByRole("status")).toHaveTextContent("刷新失败");
  });
});

describe("App project switcher", () => {
  function switcherTrigger(): HTMLElement {
    return screen.getByRole("button", { name: /当前项目/ });
  }

  async function openMenu(user: ReturnType<typeof setupUser>) {
    await user.click(switcherTrigger());
    await settle();
    return screen.getByRole("menu", { name: "切换项目" });
  }

  it("renders the no-project state and disables 不使用项目 in the menu", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);

    await renderAndSettle();
    expect(switcherTrigger()).toHaveTextContent("不使用项目");

    await openMenu(user);
    expect(screen.queryAllByRole("menuitemradio")).toHaveLength(0);
    expect(screen.getByRole("menuitem", { name: "添加项目…" })).toBeEnabled();
    expect(screen.getByRole("menuitem", { name: "不使用项目" })).toBeDisabled();
  });

  it("shows the current directory name with the full path and checks it in the menu", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);

    await renderAndSettle();
    expect(switcherTrigger()).toHaveTextContent("alpha");
    expect(switcherTrigger()).toHaveAttribute(
      "title",
      "/Users/tester/work/alpha",
    );

    await openMenu(user);
    const current = screen.getByRole("menuitemradio", { name: "alpha" });
    expect(current).toHaveAttribute("aria-checked", "true");
    expect(current).toHaveAttribute("title", "/Users/tester/work/alpha");
    expect(screen.getByRole("menuitemradio", { name: "beta" }))
      .toHaveAttribute("aria-checked", "false");
  });

  it("switches to a recent project, closes the menu, and refreshes the inventory", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);
    const switched = projectContextSchema.parse({
      currentProjectRoot: "/Users/tester/work/beta",
      recentProjectRoots: [
        "/Users/tester/work/beta",
        "/Users/tester/work/alpha",
      ],
    });
    ipcMocks.setProjectRoot.mockResolvedValue(switched);

    await renderAndSettle();
    await openMenu(user);

    ipcMocks.getProjectContext.mockResolvedValue(switched);
    await user.click(screen.getByRole("menuitemradio", { name: "beta" }));
    await settle();

    expect(ipcMocks.setProjectRoot).toHaveBeenCalledTimes(1);
    expect(ipcMocks.setProjectRoot).toHaveBeenCalledWith(
      "/Users/tester/work/beta",
    );
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    // Switching invalidates the inventory family: the home list refetches.
    expect(ipcMocks.scanInstalledAgents).toHaveBeenCalledTimes(2);
    expect(switcherTrigger()).toHaveTextContent("beta");
  });

  it("closes the menu without switching when the current project is clicked", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);

    await renderAndSettle();
    await openMenu(user);
    await user.click(screen.getByRole("menuitemradio", { name: "alpha" }));
    await settle();

    expect(ipcMocks.setProjectRoot).not.toHaveBeenCalled();
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("registers a directory through 添加项目", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.chooseProjectRoot.mockResolvedValue(twoRecentProjects);

    await renderAndSettle();
    await openMenu(user);
    await user.click(screen.getByRole("menuitem", { name: "添加项目…" }));
    await settle();

    expect(ipcMocks.chooseProjectRoot).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("stays silent when the directory picker is cancelled", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.chooseProjectRoot.mockRejectedValue(pickerCancelled);

    await renderAndSettle();
    await openMenu(user);
    await user.click(screen.getByRole("menuitem", { name: "添加项目…" }));
    await settle();

    expect(ipcMocks.chooseProjectRoot).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("clears the current project through 不使用项目", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);
    ipcMocks.clearProjectRoot.mockResolvedValue(noProject);

    await renderAndSettle();
    await openMenu(user);

    ipcMocks.getProjectContext.mockResolvedValue(noProject);
    await user.click(screen.getByRole("menuitem", { name: "不使用项目" }));
    await settle();

    expect(ipcMocks.clearProjectRoot).toHaveBeenCalledTimes(1);
    expect(switcherTrigger()).toHaveTextContent("不使用项目");
  });

  it("surfaces a switch failure in the toast", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);
    ipcMocks.setProjectRoot.mockRejectedValue(new Error("项目目录已失效"));

    await renderAndSettle();
    await openMenu(user);
    await user.click(screen.getByRole("menuitemradio", { name: "beta" }));
    await settle();

    expect(screen.getByRole("status")).toHaveTextContent("项目目录已失效");
  });

  it("disables menu actions while a switch is in flight", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.getProjectContext.mockResolvedValue(twoRecentProjects);
    let resolveSwitch: (value: typeof twoRecentProjects) => void = () =>
      undefined;
    ipcMocks.setProjectRoot.mockReturnValueOnce(
      new Promise<typeof twoRecentProjects>((resolve) => {
        resolveSwitch = resolve;
      }),
    );

    await renderAndSettle();
    await openMenu(user);
    await user.click(screen.getByRole("menuitemradio", { name: "beta" }));
    await settle();

    await openMenu(user);
    expect(screen.getByRole("menuitemradio", { name: "alpha" })).toBeDisabled();
    expect(screen.getByRole("menuitem", { name: "添加项目…" })).toBeDisabled();
    expect(screen.getByRole("menuitem", { name: "不使用项目" })).toBeDisabled();

    resolveSwitch(twoRecentProjects);
    await settle();
    expect(screen.getByRole("menuitem", { name: "添加项目…" })).toBeEnabled();
  });

  it("hides the switcher on sub-pages; settings no longer offers a current-project card", async () => {
    const user = setupUser();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scan);
    ipcMocks.listTemplates.mockResolvedValue([]);

    await renderAndSettle();
    expect(switcherTrigger()).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "设置" }));
    await settle();
    expect(screen.getByRole("heading", { name: "设置" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /当前项目/ }))
      .not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "当前项目" }))
      .not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "返回" }));
    await settle();
    expect(switcherTrigger()).toBeInTheDocument();

    // Switching projects mid-wizard would void the install preview, so the
    // create page must not render the switcher either.
    await user.click(screen.getByRole("button", { name: "新建 Subagent" }));
    await settle();
    expect(screen.queryByRole("button", { name: /当前项目/ }))
      .not.toBeInTheDocument();
  });
});
