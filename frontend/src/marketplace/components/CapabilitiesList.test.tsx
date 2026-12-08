/** The Pouvoirs déclarés as the Capabilities tab and the install window show them. */
import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { powers } from "../testing";
import CapabilitiesList from "./CapabilitiesList";

describe("CapabilitiesList", () => {
  it("frames the rights first, then what it does, then what it adds, each with its origin", () => {
    render(
      <CapabilitiesList
        powers={powers([
          { group: "rights", label: "Decides who is who: it can sign people in as anyone", origin: "identify" },
          { group: "does", label: "Adds environment variables to agents and scripts it launches", origin: "node_env, session_env" },
          { group: "adds", label: "Adds commands to pdo ext", origin: "cli" },
        ])}
      />,
    );
    const rights = screen.getByTestId("marketplace-rights");
    expect(within(rights).getByRole("heading", { name: "Rights and identity" })).toBeInTheDocument();
    expect(within(rights).getByText("identify")).toBeInTheDocument();
    expect(within(rights).queryByText("cli")).toBeNull();
    const items = screen.getAllByRole("listitem").map((item) => item.textContent);
    expect(items).toEqual([
      "Decides who is who: it can sign people in as anyoneidentify",
      "Adds environment variables to agents and scripts it launchesnode_env, session_env",
      "Adds commands to pdo extcli",
    ]);
  });

  it("names a hook the core cannot describe, with its own mark", () => {
    render(
      <CapabilitiesList
        powers={powers([
          { group: "does", label: "Uses the hook on_tick, which this PDO cannot describe", origin: "on_tick", unknown: true },
        ])}
      />,
    );
    const item = screen.getByRole("listitem");
    expect(item).toHaveTextContent("Uses the hook on_tick, which this PDO cannot describe");
    expect(item).toHaveAttribute("data-unknown", "true");
  });

  it("says an extension that declares no hook receives them all, among the rights", () => {
    render(
      <CapabilitiesList
        powers={powers([
          {
            group: "rights",
            label: "Receives every hook, those that decide rights included: it declares none",
            origin: "no hook declared",
          },
        ])}
      />,
    );
    expect(screen.getByTestId("marketplace-rights")).toHaveTextContent("no hook declared");
  });

  it("always ends with the warning that it runs unconfined", () => {
    render(<CapabilitiesList powers={powers([])} />);
    expect(screen.queryByTestId("marketplace-rights")).toBeNull();
    expect(screen.getByText("Runs with PDO's rights, unconfined")).toBeInTheDocument();
    expect(screen.getByText(/the other extensions' data and secrets included/)).toBeInTheDocument();
  });
});
