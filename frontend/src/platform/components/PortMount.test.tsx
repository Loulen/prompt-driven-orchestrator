// CORE-595 — a mount de port in its tab: a sandboxed frame on its entry link, kept loaded
// while another tab shows, « Opening » until it loads; the tab's tools (where the app runs,
// Reload, the two links to copy, a browser tab of its own); the guide moving the frame at the
// app's origin; the page unmounted told once, its tab kept until closed.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import type { InstanceSettings } from "../../settings/model/settings";
import type { ListedPageMount } from "../api/pages";

const { fetchSettingsMock, copyMock, fetchPageMountsMock, fetchPortAnswersMock } = vi.hoisted(() => ({
  fetchSettingsMock: vi.fn(),
  copyMock: vi.fn(),
  fetchPageMountsMock: vi.fn(),
  fetchPortAnswersMock: vi.fn(),
}));
vi.mock("../../settings/api/settings", () => ({ fetchSettings: fetchSettingsMock }));
vi.mock("../../shared/lib/clipboard", () => ({ copyToClipboard: copyMock }));
vi.mock("../api/pages", () => ({ fetchPageMounts: fetchPageMountsMock, fetchPortAnswers: fetchPortAnswersMock }));

import { useMountedPages } from "../store/mountedPages";
import MountedPageView from "./MountedPageView";
import { PageTabActions, PageTabButtons } from "./PageTabs";
import { PROBE_EVERY_MS } from "./PortMountFrame";

const shop: ListedPageMount = {
  name: "pbc-50",
  port: 5150,
  run_id: "r1",
  node_id: "dev",
  created_at: "now",
  owner: null,
  project_id: null,
  guide: [
    { title: "Log in", text: "", link: "/login?as=manager" },
    { title: "Live line", text: "", link: "#notifs" },
  ],
  entry: "https://pdo.example.net/pages/pbc-50/open",
  origin: "https://pbc-50.pages.pdo.example.net",
  runner: "aws-2",
};

const toasts = () => useToasts.getState().toasts.map((t) => t.message);

beforeEach(() => {
  localStorage.clear();
  resetToasts();
  useMountedPages.getState().reset();
  fetchSettingsMock.mockReset().mockResolvedValue({
    public_url: { effective: "https://pdo.example.net", source: "stored", stored: null, env: null, default: "" },
  } as unknown as InstanceSettings);
  copyMock.mockReset().mockResolvedValue(true);
  fetchPageMountsMock.mockReset().mockResolvedValue([shop]);
  fetchPortAnswersMock.mockReset().mockResolvedValue({ answers: true });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("a mount de port's frame", () => {
  it("enters the app through PDO in a sandbox that cannot replace PDO, « Opening » until it loads", async () => {
    useMountedPages.getState().openPage(shop);
    render(<MountedPageView page={shop} />);
    const frame = screen.getByTestId("mounted-page-frame");
    expect(frame).toHaveAttribute("src", "/pages/pbc-50/open");
    const sandbox = frame.getAttribute("sandbox") ?? "";
    expect(sandbox.split(" ")).toEqual(
      expect.arrayContaining(["allow-scripts", "allow-same-origin", "allow-forms", "allow-popups", "allow-modals"]),
    );
    expect(sandbox).not.toContain("allow-top-navigation");
    expect(screen.getByTestId("port-mount-opening")).toHaveTextContent("Opening pbc-50");
    fireEvent.load(frame);
    expect(screen.queryByTestId("port-mount-opening")).toBeNull();
    await waitFor(() => expect(fetchPortAnswersMock).toHaveBeenCalledWith("pbc-50"));
  });

  it("follows the guide at the app's own origin, an anchor on its last page, and Reload loads the last place again", () => {
    useMountedPages.getState().openPage(shop);
    render(<MountedPageView page={shop} />);
    fireEvent.load(screen.getByTestId("mounted-page-frame"));
    act(() => useMountedPages.getState().goInPage("pbc-50", "/login?as=manager"));
    expect(screen.getByTestId("mounted-page-frame")).toHaveAttribute(
      "src",
      "https://pbc-50.pages.pdo.example.net/login?as=manager",
    );
    act(() => useMountedPages.getState().goInPage("pbc-50", "#notifs"));
    expect(screen.getByTestId("mounted-page-frame")).toHaveAttribute(
      "src",
      "https://pbc-50.pages.pdo.example.net/login?as=manager#notifs",
    );
    const before = screen.getByTestId("mounted-page-frame");
    act(() => useMountedPages.getState().reloadPage("pbc-50"));
    const after = screen.getByTestId("mounted-page-frame");
    expect(after).not.toBe(before);
    expect(after).toHaveAttribute("src", "https://pbc-50.pages.pdo.example.net/login?as=manager#notifs");
    expect(screen.getByTestId("port-mount-opening")).toBeInTheDocument();
  });

  it("stays loaded, hidden, while another tab shows, and probes only while shown", async () => {
    vi.useFakeTimers();
    useMountedPages.getState().openPage(shop);
    const { rerender } = render(<MountedPageView page={shop} shown />);
    const frame = screen.getByTestId("mounted-page-frame");
    await act(async () => {});
    expect(fetchPortAnswersMock).toHaveBeenCalledTimes(1);
    await act(async () => vi.advanceTimersByTime(PROBE_EVERY_MS));
    expect(fetchPortAnswersMock).toHaveBeenCalledTimes(2);
    rerender(<MountedPageView page={shop} shown={false} />);
    expect(screen.getByTestId("mounted-page-view")).not.toBeVisible();
    expect(screen.getByTestId("mounted-page-frame")).toBe(frame);
    await act(async () => vi.advanceTimersByTime(3 * PROBE_EVERY_MS));
    expect(fetchPortAnswersMock).toHaveBeenCalledTimes(2);
  });

  it("says once that the page is no longer mounted, keeps the tab, and Close the tab closes it", async () => {
    fetchPortAnswersMock.mockResolvedValue(null);
    useMountedPages.getState().openPage(shop);
    render(<MountedPageView page={shop} />);
    expect(await screen.findByTestId("mounted-page-gone")).toHaveTextContent("pbc-50 is no longer mounted");
    expect(screen.queryByTestId("mounted-page-frame")).toBeNull();
    expect(toasts()).toEqual(["Page “pbc-50” is no longer mounted."]);
    expect(useMountedPages.getState().tabs.map((t) => t.name)).toEqual(["pbc-50"]);
    fireEvent.click(screen.getByTestId("mounted-page-close"));
    expect(useMountedPages.getState().tabs).toEqual([]);
  });
});

describe("a mount de répertoire's frame", () => {
  it("does not replay the guide's last request when its tab opens again", () => {
    const design: ListedPageMount = { ...shop, name: "design", port: undefined, directory: "/srv/design" } as never;
    delete (design as { port?: number }).port;
    useMountedPages.getState().goInPage("design", "sub/b.html");
    render(<MountedPageView page={design} />);
    expect(screen.getByTestId("mounted-page-frame")).toHaveAttribute("src", "/pages/design/");
    act(() => useMountedPages.getState().goInPage("design", "sub/c.html"));
    expect(screen.getByTestId("mounted-page-frame").getAttribute("src")).toBe("/pages/design/sub/c.html");
  });
});

describe("a mount de port's tab", () => {
  it("shows an app window, its tooltip where the app runs", () => {
    useMountedPages.getState().openPage(shop);
    useMountedPages.getState().openPage({ ...shop, name: "local", runner: null, origin: "http://local.pages.localhost:5272" });
    render(<PageTabButtons />);
    expect(screen.getByTestId("page-tab-pbc-50")).toHaveAttribute(
      "title",
      "https://pbc-50.pages.pdo.example.net  ·  port 5150 on Runner aws-2",
    );
    expect(screen.getByTestId("page-tab-local")).toHaveAttribute(
      "title",
      "http://local.pages.localhost:5272  ·  port 5150 on the daemon's machine",
    );
    expect(screen.getByTestId("page-tab-label-pbc-50").querySelector(".font-mono")).toHaveTextContent("pbc-50");
  });

  it("stays open when showing it finds the page unmounted, and says so", async () => {
    fetchPageMountsMock.mockResolvedValue([]);
    useMountedPages.getState().openPage(shop);
    useMountedPages.getState().showPage(null);
    render(<PageTabButtons />);
    fireEvent.click(screen.getByTestId("page-tab-label-pbc-50"));
    await waitFor(() => expect(useMountedPages.getState().gone).toEqual(["pbc-50"]));
    expect(useMountedPages.getState().tabs.map((t) => t.name)).toEqual(["pbc-50"]);
    expect(toasts()).toEqual(["Page “pbc-50” is no longer mounted."]);
  });
});

describe("a mount de port's tools", () => {
  it("name the Runner and the port, red once the app does not answer", () => {
    useMountedPages.getState().openPage(shop);
    render(<PageTabActions name="pbc-50" />);
    const chip = screen.getByTestId("port-mount-chip");
    expect(chip).toHaveTextContent("aws-2 · :5150");
    expect(chip).toHaveAttribute("data-state", "up");
    act(() => useMountedPages.getState().setAnswers("pbc-50", { answers: false, reason: "connection refused" }));
    expect(chip).toHaveAttribute("data-state", "down");
    expect(chip.querySelector(".d-chip")).toHaveAttribute("title", "The app on port 5150 of aws-2 does not answer: connection refused");
  });

  it("name the daemon's machine for a mount outside any Runner, as its 502 page does", () => {
    useMountedPages.getState().openPage({ ...shop, runner: null });
    render(<PageTabActions name="pbc-50" />);
    const chip = screen.getByTestId("port-mount-chip");
    expect(chip).toHaveTextContent("daemon · :5150");
    expect(chip.querySelector(".d-chip")).toHaveAttribute("title", "Port 5150 on the daemon's machine");
    act(() => useMountedPages.getState().setAnswers("pbc-50", { answers: false, reason: "connection refused" }));
    expect(chip.querySelector(".d-chip")).toHaveAttribute(
      "title",
      "The app on port 5150 of the daemon's machine does not answer: connection refused",
    );
  });

  it("reload the frame", () => {
    useMountedPages.getState().openPage(shop);
    render(<PageTabActions name="pbc-50" />);
    fireEvent.click(screen.getByTestId("port-mount-reload"));
    expect(useMountedPages.getState().frameRequest).toMatchObject({ name: "pbc-50", link: null });
  });

  it("copy the tab with its guide, or the app alone, under the Public URL", async () => {
    useMountedPages.getState().openPage(shop);
    render(<PageTabActions name="pbc-50" />);
    fireEvent.click(screen.getByTestId("page-copy-link"));
    fireEvent.click(await screen.findByText("Link to this tab, with the guide"));
    await waitFor(() => expect(copyMock).toHaveBeenCalledWith("https://pdo.example.net/#/pages/pbc-50"));
    fireEvent.click(screen.getByTestId("page-copy-link"));
    fireEvent.click(await screen.findByText("Link to the app alone"));
    await waitFor(() => expect(copyMock).toHaveBeenCalledWith("https://pdo.example.net/pages/pbc-50/open"));
  });

  it("open the app alone in a browser tab of its own, reused", () => {
    useMountedPages.getState().openPage(shop);
    render(<PageTabActions name="pbc-50" />);
    const open = screen.getByTestId("page-open-alone");
    expect(open).toHaveAttribute("href", "/pages/pbc-50/open");
    expect(open).toHaveAttribute("target", "pdo-page-pbc-50");
    expect(open).toHaveAttribute("rel", "noopener");
  });

  it("open the app alone without an opener, and bring the same tab back at the next click", () => {
    const tab = { opener: {} as unknown, location: { href: "" }, closed: false, focus: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    useMountedPages.getState().openPage(shop);
    render(<PageTabActions name="pbc-50" />);
    fireEvent.click(screen.getByTestId("page-open-alone"), { ctrlKey: true });
    expect(open).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("page-open-alone"));
    expect(open).toHaveBeenCalledWith("", "pdo-page-pbc-50");
    expect(tab.opener).toBeNull();
    expect(tab.location.href).toBe("/pages/pbc-50/open");
    fireEvent.click(screen.getByTestId("page-open-alone"));
    expect(open).toHaveBeenCalledTimes(1);
    expect(tab.focus).toHaveBeenCalled();
    tab.closed = true;
    fireEvent.click(screen.getByTestId("page-open-alone"));
    expect(open).toHaveBeenCalledTimes(2);
    open.mockRestore();
  });

  it("are gone with the page", () => {
    useMountedPages.getState().openPage(shop);
    useMountedPages.getState().markGone("pbc-50");
    render(<PageTabActions name="pbc-50" />);
    expect(screen.queryByTestId("port-mount-chip")).toBeNull();
  });
});
