import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ListedPageMount } from "../api/pages";

const fetchPageMounts = vi.hoisted(() => vi.fn<() => Promise<ListedPageMount[]>>());
vi.mock("../api/pages", () => ({ fetchPageMounts }));
import { useMountedPages } from "../store/mountedPages";
import { usePages } from "../../shared/extensions/deepLink";
import NodePagesSection, { OpenNodePageButton } from "./NodePagesSection";

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();
const grilling: ListedPageMount = {
  name: "grilling",
  directory: "/srv/grilling",
  run_id: "r1",
  node_id: "ask",
  created_at: minutesAgo(3),
  owner: null,
  project_id: null,
  guide: null,
};
const app: ListedPageMount = {
  name: "prototype",
  port: 5173,
  run_id: "r1",
  node_id: "ask",
  created_at: minutesAgo(28),
  owner: null,
  project_id: null,
  guide: null,
};

describe("the pages a node mounted, in its panel", () => {
  beforeEach(() => {
    useMountedPages.getState().reset();
    fetchPageMounts.mockReset().mockResolvedValue([grilling, app]);
  });

  it("show nothing for a node without a page", () => {
    render(<NodePagesSection pages={[]} />);
    expect(screen.queryByTestId("node-pages-section")).toBeNull();
  });

  it("list each page in the order given, with its count and when it was mounted", () => {
    render(<NodePagesSection pages={[grilling, app]} />);
    const section = screen.getByTestId("node-pages-section");
    expect(within(section).getByText("Pages")).toBeInTheDocument();
    expect(within(section).getByText("2")).toBeInTheDocument();
    const rows = screen.getAllByTestId("node-page-row");
    expect(rows.map((row) => row.getAttribute("data-page"))).toEqual(["grilling", "prototype"]);
    expect(within(rows[0]!).getByTestId("node-page-mounted")).toHaveTextContent(/^mounted 3 min/);
  });

  it("open a page alone: a directory at its address, an app through its entry", () => {
    render(<NodePagesSection pages={[grilling, app]} />);
    const [directory, port] = screen.getAllByTestId("node-page-open-alone");
    expect(directory).toHaveAttribute("href", "/pages/grilling/");
    expect(directory).toHaveAccessibleName("Open grilling alone");
    expect(port).toHaveAttribute("href", "/pages/prototype/open");
  });

  it("open a page in the center from anywhere on its card, over an extension page", () => {
    usePages.setState({ open: { key: "k", extension: "x", location: "topbar/start", path: "" }, requested: null });
    render(<NodePagesSection pages={[grilling, app]} />);
    fireEvent.click(screen.getAllByTestId("node-page-mounted")[1]!);
    expect(useMountedPages.getState().active).toBe("prototype");
    expect(usePages.getState().open).toBeNull();
    const [byName, byArrow] = screen.getAllByRole("button", { name: "Open grilling in PDO" });
    fireEvent.click(byArrow!);
    expect(byName).toHaveTextContent("grilling");
    expect(useMountedPages.getState().active).toBe("grilling");
    expect(useMountedPages.getState().tabs.map((tab) => tab.name)).toEqual(["prototype", "grilling"]);
    expect(useMountedPages.getState().gone).toEqual([]);
  });

  it("say so in its tab when the page was unmounted since by someone else", async () => {
    fetchPageMounts.mockResolvedValue([app]);
    render(<NodePagesSection pages={[grilling, app]} />);
    fireEvent.click(screen.getAllByTestId("node-page-mounted")[0]!);
    expect(useMountedPages.getState().active).toBe("grilling");
    await waitFor(() => expect(useMountedPages.getState().gone).toEqual(["grilling"]));
  });
});

describe("the wait banner's way to the newest page", () => {
  beforeEach(() => {
    useMountedPages.getState().reset();
    fetchPageMounts.mockReset().mockResolvedValue([grilling]);
  });

  it("names the page and opens it in the center", () => {
    render(<OpenNodePageButton page={grilling} />);
    fireEvent.click(screen.getByRole("button", { name: "Open grilling" }));
    expect(useMountedPages.getState().active).toBe("grilling");
  });

  it("keeps the page's name whole in its tooltip, for a narrow panel that cuts the label", () => {
    render(<OpenNodePageButton page={grilling} />);
    const button = screen.getByRole("button", { name: "Open grilling" });
    expect(button).toHaveAttribute("title", "Open grilling in PDO");
    expect(button).toHaveClass("ri-banner__page");
  });
});
