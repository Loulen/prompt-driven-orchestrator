/**
 * CORE-396: the disk indicator sits in the status bar, before the version,
 * read from the shared disk health store.
 */
import { render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { DiskHealth } from "../shared/generated/DiskHealth";
import { resetDiskHealth } from "../run/store/diskHealth";
import StatusBar from "./StatusBar";

const GB = 1024 ** 3;
const answer = vi.fn<() => Promise<DiskHealth>>();
vi.mock("../run/api/diskHealth", () => ({ fetchDiskHealth: () => answer() }));

afterEach(() => resetDiskHealth());

describe("StatusBar — the disk of the runs", () => {
  it("shows the indicator at warn, before the version", async () => {
    answer.mockResolvedValue({
      level: "warn",
      thresholds: { warn_pct: 80, critical_pct: 90 },
      filesystems: [{ mount: "/home", total_bytes: 300 * GB, available_bytes: 48 * GB, used_pct: 84, level: "warn" }],
      runs: [],
      measured_at: null,
    });
    render(<StatusBar status="connected" sessions={{ live: 0, cap: 4, version: "2.0.0" }} update={null} onOpenVersion={() => {}} />);
    const indicator = await screen.findByTestId("disk-indicator");
    expect(indicator).toHaveTextContent("84%");
    const version = screen.getByTestId("statusbar-version");
    expect(indicator.compareDocumentPosition(version) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});
