import { describe, expect, it } from "vitest";
import { ApiError } from "../../shared/http/client";
import { brandName } from "../../shared/ui/brand/brand";
import { draftAfterTerminal, draftKeptMessage, inputKeptMessage, inputRefusal } from "./draftTerminal";

const refused = (error: string) => new ApiError("refused", { status: 409, body: { error, message: "the daemon says" } });

describe("the Brouillon across the terminal", () => {
  it("reads the stable reason of a refusal", () => {
    expect(inputRefusal(refused("not_pilot"))).toBe("not_pilot");
    expect(inputRefusal(new Error("offline"))).toBeNull();
  });

  it("says in one line why the draft or the input stayed where it was", () => {
    expect(draftKeptMessage(refused("not_pilot"))).toBe("Someone else has the terminal: your draft stays in the reply box");
    expect(draftKeptMessage(refused("input_not_supported"))).toContain("cannot type into this harness's input");
    expect(inputKeptMessage(refused("input_not_supported"))).toBe(
      `${brandName()} cannot read this harness's input: your text stays in the terminal`,
    );
    expect(inputKeptMessage(refused("odd"))).toBe("Your text stays in the terminal: the daemon says");
  });

  it("takes the input back after what the box still held", () => {
    expect(draftAfterTerminal("", "completed in the TUI")).toBe("completed in the TUI");
    expect(draftAfterTerminal("kept", "")).toBe("kept");
    expect(draftAfterTerminal("kept", "typed there")).toBe("kept\ntyped there");
  });
});
