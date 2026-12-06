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
