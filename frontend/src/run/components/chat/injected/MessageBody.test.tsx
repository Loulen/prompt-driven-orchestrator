import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import MessageBody from "./MessageBody";
import { isRenderable } from "./catalog";

const TABLE = 'root = Table(["Name","Score"], [["b", 10], ["a", 9]], "Results")';
const msg = (src: string) => "Intro\n```openui\n" + src + "\n```\nOutro";

describe("isRenderable", () => {
  it("accepts a complete table", () => expect(isRenderable(TABLE)).toBe(true));
  it.each([
    ["unknown component", 'root = Chart([1])'],
    ["wrong type", 'root = Table(["A"], 3)'],
    ["partial", 'root = Table(["A"], [["x"],'],
    ["no root", 'x = Table(["A"], [["x"]])'],
    ["prose", "hello"],
    ["script", '<script>alert(1)</script>'],
  ])("refuses %s", (_n, src) => expect(isRenderable(src)).toBe(false));
});

describe("MessageBody", () => {
  it("renders the table with the text around it and sorts on a header click", async () => {
    render(<MessageBody text={msg(TABLE)} />);
    expect(screen.getByText("Intro")).toBeInTheDocument();
    expect(screen.getByText("Outro")).toBeInTheDocument();
    const table = screen.getByTestId("injected-table");
    expect(within(table).getByText("Results")).toBeInTheDocument();
    const firstCell = () => within(table).getAllByRole("row")[1].querySelector("td")!.textContent;
    expect(firstCell()).toBe("b");
    await userEvent.click(within(table).getByRole("button", { name: "Name" }));
    expect(firstCell()).toBe("a");
    expect(within(table).getByRole("columnheader", { name: "Name" })).toHaveAttribute("aria-sort", "ascending");
  });
  it.each([
    ["invalid", 'root = Table(["A"], 3)'],
    ["unknown component", "root = Chart([1])"],
    ["partial", 'root = Table(["A"], [["x"],'],
  ])("shows a %s block as text and keeps the rest", (_n, src) => {
    render(<MessageBody text={msg(src)} />);
    expect(screen.queryByTestId("injected-table")).toBeNull();
    expect(screen.getByTestId("injected-fallback")).toHaveTextContent(src);
    expect(screen.getByText("Intro")).toBeInTheDocument();
    expect(screen.getByText("Outro")).toBeInTheDocument();
  });
  it("never runs agent HTML", () => {
    const { container } = render(<MessageBody text={msg('<img src=x onerror="alert(1)">')} />);
    expect(container.querySelector("img")).toBeNull();
  });
});

const CHARTS: [string, string, string[], string[]][] = [
  ["bar", 'root = Chart("bar", ["Mon","Tue"], [{name:"Runs", values:[3,5]}], "Runs per day")', ["Runs"], ["3", "5"]],
  ["line", 'root = Chart("line", ["Mon","Tue"], [{name:"Done", values:[3,5]}, {name:"Failed", values:[1,2]}])', ["Done", "Failed"], ["3", "5", "1", "2"]],
  ["pie", 'root = Chart("pie", ["Done","Failed"], [{name:"Share", values:[7,3]}])', ["Done", "Failed"], ["7", "3"]],
  ["scatter", 'root = Chart("scatter", ["1","2.5"], [{name:"Cost", values:[4,6]}])', ["Cost"], ["4", "6"]],
];

describe("chart (CORE-470)", () => {
  it.each(CHARTS)("%s shows its legend and its values", (kind, src, legend, values) => {
    render(<MessageBody text={msg(src)} />);
    const chart = screen.getByTestId("injected-chart");
    expect(chart).toHaveAttribute("data-kind", kind);
    const leg = within(screen.getByTestId("injected-chart-legend"));
    legend.forEach((l) => expect(leg.getByText(l)).toBeInTheDocument());
    const cells = within(screen.getByTestId("injected-chart-values")).getAllByRole("cell").map((c) => c.textContent);
    expect(cells).toEqual(expect.arrayContaining(values));
    expect(screen.getByText("Outro")).toBeInTheDocument();
  });
  it("shows the caption", () => {
    render(<MessageBody text={msg(CHARTS[0][1])} />);
    expect(screen.getByText("Runs per day")).toBeInTheDocument();
  });
  it.each([
    ["empty", 'root = Chart("line", [], [])'],
    ["ragged", 'root = Chart("line", ["a","b"], [{name:"x", values:[1]}])'],
    ["unknown kind", 'root = Chart("radar", ["a"], [{name:"x", values:[1]}])'],
    ["text values", 'root = Chart("bar", ["a"], [{name:"x", values:["many"]}])'],
    ["negative pie", 'root = Chart("pie", ["a","b"], [{name:"x", values:[-1,2]}])'],
    ["partial", 'root = Chart("line", ["a"], [{name:"x", values:[1'],
  ])("shows a %s chart as text", (_n, src) => {
    render(<MessageBody text={msg(src)} />);
    expect(screen.queryByTestId("injected-chart")).toBeNull();
    expect(screen.getByTestId("injected-fallback")).toHaveTextContent("Chart(");
  });
  it("keeps a table and a chart in the same message", () => {
    render(<MessageBody text={msg(TABLE) + "\n" + msg(CHARTS[1][1])} />);
    expect(screen.getByTestId("injected-table")).toBeInTheDocument();
    expect(screen.getByTestId("injected-chart")).toBeInTheDocument();
  });
});
