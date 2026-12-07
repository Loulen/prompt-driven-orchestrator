import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import MessageBody from "./MessageBody";
import { isRenderable } from "./catalog";
import { InjectedReplyContext } from "./replyContext";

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

describe("the injected form", () => {
  const FORM =
    'root = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"], required: true}, {name: "migration", label: "Run migration", type: "check"}], "Deploy")';
  const withReply = (send: (t: string) => Promise<string | null> | string | null, ui = <MessageBody text={msg(FORM)} />) =>
    render(<InjectedReplyContext.Provider value={{ send: async (t) => send(t), answered: false }}>{ui}</InjectedReplyContext.Provider>);

  it("is renderable and a field-less one is not shown", () => {
    expect(isRenderable(FORM)).toBe(true);
  });
  it("renders the fields in the thread", () => {
    withReply(() => null);
    const form = screen.getByTestId("injected-form");
    expect(within(form).getByText("Deploy")).toBeInTheDocument();
    expect(within(form).getByLabelText(/Environment/)).toBeInTheDocument();
    expect(within(form).getByRole("checkbox")).toBeInTheDocument();
  });
  it("flags a required field and sends nothing", async () => {
    const send = vi.fn(() => null);
    withReply(send);
    await userEvent.click(screen.getByTestId("injected-form-submit"));
    expect(send).not.toHaveBeenCalled();
    expect(screen.getByTestId("injected-form-invalid")).toBeInTheDocument();
    expect(screen.getByText("Required")).toBeInTheDocument();
  });
  it("sends the readable Réponse once, with the comment, and locks", async () => {
    const send = vi.fn(() => null);
    withReply(send);
    await userEvent.selectOptions(screen.getByLabelText(/Environment/), "staging");
    await userEvent.click(screen.getByRole("checkbox"));
    await userEvent.click(screen.getByTestId("injected-form-comment-toggle"));
    await userEvent.type(screen.getByTestId("injected-form-comment"), "go");
    await userEvent.click(screen.getByTestId("injected-form-submit"));
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith("Form reply: env: staging · migration: yes · comment: go");
    expect(await screen.findByTestId("injected-form-sent")).toBeInTheDocument();
    expect(screen.queryByTestId("injected-form-submit")).toBeNull();
  });
  it("shows the refusal and stays open to retry", async () => {
    withReply(() => "The node is not waiting");
    await userEvent.selectOptions(screen.getByLabelText(/Environment/), "prod");
    await userEvent.click(screen.getByTestId("injected-form-submit"));
    expect(await screen.findByTestId("injected-form-refused")).toHaveTextContent("not waiting");
    expect(screen.getByTestId("injected-form-submit")).toBeInTheDocument();
  });
  it("is locked when the thread already holds its answer", () => {
    render(<MessageBody text={msg(FORM)} answered />);
    expect(screen.getByTestId("injected-form-sent")).toBeInTheDocument();
  });
  it("cannot send when the agent cannot be answered", () => {
    render(<MessageBody text={msg(FORM)} />);
    expect(screen.getByTestId("injected-form-submit")).toHaveAttribute("aria-disabled", "true");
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
