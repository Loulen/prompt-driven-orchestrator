import { useState } from "react";
import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MultiSelect } from "./MultiSelect";

const OPTIONS = ["auto-triage", "disk-janitor", "grill", "implement-loop", "plan", "review", "triage"].map((v) => ({
  value: v,
  label: v,
}));

function Harness({ initial = [] as string[], options = OPTIONS }) {
  const [values, setValues] = useState(initial);
  return <MultiSelect label="Pipeline" plural="pipelines" values={values} onChange={setValues} options={options} />;
}

describe("MultiSelect (CORE-377)", () => {
  it("sums the choice up on its trigger: All, the value, N <plural>", async () => {
    const user = userEvent.setup();
    render(<Harness options={OPTIONS.slice(0, 3)} />);
    const trigger = screen.getByRole("button", { name: "Pipeline" });
    expect(trigger).toHaveTextContent("All");
    await user.click(trigger);
    await user.click(screen.getByRole("option", { name: "grill" }));
    expect(trigger).toHaveTextContent("grill");
    await user.click(screen.getByRole("option", { name: "auto-triage" }));
    expect(trigger).toHaveTextContent("2 pipelines");
    expect(trigger).toHaveAttribute("data-active");
    expect(screen.getByTestId("multi-select-count")).toHaveTextContent("2 selected");
    // A second click unticks; the list stays open between choices.
    await user.click(screen.getByRole("option", { name: "grill" }));
    expect(trigger).toHaveTextContent("auto-triage");
  });

  it("keeps one value alone with « Only », and clears with « All »", async () => {
    const user = userEvent.setup();
    render(<Harness initial={["grill", "plan"]} />);
    await user.click(screen.getByRole("button", { name: "Pipeline" }));
    await user.click(within(screen.getByRole("option", { name: "review" })).getByText("Only"));
    expect(screen.getByRole("button", { name: "Pipeline" })).toHaveTextContent("review");
    await user.click(screen.getByRole("button", { name: "All" }));
    expect(screen.getByRole("button", { name: "Pipeline" })).toHaveTextContent("All");
  });

  it("searches the list beyond 6 values", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole("button", { name: "Pipeline" }));
    await user.type(screen.getByRole("textbox", { name: "Pipeline" }), "tri");
    expect(screen.getAllByRole("option").map((o) => o.textContent?.replace("Only", ""))).toEqual(["auto-triage", "triage"]);
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Pipeline" })).toHaveTextContent("auto-triage");
  });
});
