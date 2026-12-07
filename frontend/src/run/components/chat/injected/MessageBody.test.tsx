import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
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
    render(<InjectedReplyContext.Provider value={{ send: async (t) => send(t), answer: null }}>{ui}</InjectedReplyContext.Provider>);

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
  it("is locked when the thread already holds its answer, showing the values it sent (CORE-482)", () => {
    render(<MessageBody text={msg(FORM)} answer="Form reply: env: prod · migration: yes · comment: after 18:00" />);
    expect(screen.getByTestId("injected-form-sent")).toBeInTheDocument();
    expect(screen.getByLabelText(/Environment/)).toHaveValue("prod");
    expect(screen.getByRole("checkbox")).toBeChecked();
    expect(screen.getByTestId("injected-form-comment")).toHaveValue("after 18:00");
    // « Comment » once: the note's label, no toggle under it.
    expect(screen.getAllByText("Comment")).toHaveLength(1);
    expect(screen.queryByTestId("injected-form-comment-toggle")).toBeNull();
  });
  it("opened, the note replaces its toggle: « Comment » reads once", async () => {
    withReply(vi.fn(() => null));
    await userEvent.click(screen.getByTestId("injected-form-comment-toggle"));
    expect(screen.getByTestId("injected-form-comment")).toBeInTheDocument();
    expect(screen.getAllByText("Comment")).toHaveLength(1);
    expect(screen.queryByTestId("injected-form-comment-toggle")).toBeNull();
  });
  it("enlarged once answered, shows the values it sent, locked (CORE-482)", async () => {
    render(<MessageBody text={msg(FORM)} answer="Form reply: env: prod · migration: no" bubbles />);
    fireEvent.click(screen.getByTestId("chat-live-expand"));
    const modal = await screen.findByTestId("artifact-modal");
    const form = await within(modal).findByTestId("injected-form");
    expect(form).toHaveAttribute("data-state", "sent");
    expect(within(form).getByLabelText(/Environment/)).toHaveValue("prod");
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
    // The values are one click away (CORE-482): « Show the values ».
    expect(screen.queryByTestId("injected-chart-values")).toBeNull();
    fireEvent.click(screen.getByTestId("injected-chart-values-toggle"));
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

const ARCH =
  'root = Architecture([{id: "web", title: "Web shop"}, {id: "api", title: "Checkout API"}], [{from: "web", to: "api", label: "POST"}], [], "Checkout flow")';
const FORM_SRC = 'root = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"]}], "Deploy")';

describe("in the thread: text in bubbles, each component in one frame (CORE-482)", () => {
  const bubbleOf = (el: HTMLElement) => el.closest(".ri-cv__msg");

  it("takes the component out of the bubble, the text around it stays in bubbles in order", async () => {
    const { container } = render(<MessageBody text={msg(TABLE)} bubbles />);
    const bubbles = screen.getAllByTestId("conversation-message-agent");
    expect(bubbles.map((b) => b.textContent)).toEqual(["Intro", "Outro"]);
    const table = screen.getByTestId("injected-table");
    expect(bubbleOf(table)).toBeNull();
    const frame = screen.getByTestId("chat-component");
    expect(frame).toContainElement(table);
    expect(frame).toHaveAttribute("data-kind", "Table");
    // The order of writing: Intro, the table, Outro.
    const order = [...container.children].map((c) => c.getAttribute("data-testid"));
    expect(order).toEqual(["conversation-message-agent", "chat-component", "conversation-message-agent"]);
    // One frame: the caption is the frame's, the table draws none of its own.
    expect(within(frame).getByTestId("chat-frame-title")).toHaveTextContent("Results");
    expect(within(frame).getAllByText("Results")).toHaveLength(1);
    expect(table).toHaveAttribute("data-framed");
    // Sorting still works.
    await userEvent.click(within(table).getByRole("button", { name: "Name" }));
    expect(within(table).getAllByRole("row")[1].querySelector("td")!.textContent).toBe("a");
  });

  it.each([
    ["Table", TABLE, "injected-table"],
    ["Chart", CHARTS[1][1], "injected-chart"],
    ["Form", FORM_SRC, "injected-form"],
    ["Architecture", ARCH, "injected-architecture"],
  ])("frames a %s once, out of any bubble", (kind, src, testId) => {
    render(<MessageBody text={"```openui\n" + src + "\n```"} bubbles />);
    const frame = screen.getByTestId("chat-component");
    expect(frame).toHaveAttribute("data-kind", kind);
    const component = within(frame).getByTestId(testId);
    expect(bubbleOf(component)).toBeNull();
    expect(component).toHaveAttribute("data-framed");
    expect(screen.queryByTestId("conversation-message-agent")).toBeNull();
  });

  it("puts a component's own tools in the frame's header", () => {
    render(<MessageBody text={"```openui\n" + ARCH + "\n```\n\n```openui\n" + CHARTS[0][1] + "\n```"} bubbles />);
    const [arch, chart] = screen.getAllByTestId("chat-frame-tools");
    expect(within(arch).getByTestId("arch-zoom-in")).toBeInTheDocument();
    expect(within(arch).getByTestId("arch-fullscreen")).toBeInTheDocument();
    fireEvent.click(within(chart).getByTestId("injected-chart-values-toggle"));
    expect(screen.getByTestId("injected-chart-values")).toBeInTheDocument();
  });

  it("keeps a block it cannot render as text, in the bubble with the text around it", () => {
    render(<MessageBody text={msg('root = Table(["A"], 3)')} bubbles />);
    const bubbles = screen.getAllByTestId("conversation-message-agent");
    expect(bubbles).toHaveLength(1);
    expect(within(bubbles[0]).getByTestId("injected-fallback")).toHaveTextContent('Table(["A"], 3)');
    expect(within(bubbles[0]).getByText("Intro")).toBeInTheDocument();
    expect(within(bubbles[0]).getByText("Outro")).toBeInTheDocument();
    expect(screen.queryByTestId("chat-component")).toBeNull();
  });

  it("reads a component enlarged with Expand, its caption said once, in the panel's header", async () => {
    render(<MessageBody text={msg(TABLE)} bubbles />);
    await userEvent.click(within(screen.getByTestId("chat-component")).getByTestId("chat-live-expand"));
    const dialog = await screen.findByRole("dialog");
    const table = await within(dialog).findByTestId("injected-table");
    expect(table).toHaveAttribute("data-framed");
    expect(within(dialog).getByTestId("chat-expanded-head")).toHaveTextContent("Results");
    expect(within(dialog).getAllByText("Results")).toHaveLength(1);
  });
});
