import { describe, expect, it } from "vitest";
import { formatDiskBytes } from "./formatDiskBytes";

const KB = 1024;
const MB = KB * 1024;
const GB = MB * 1024;

describe("formatDiskBytes", () => {
  it("counts in binary units, one decimal under 10, none from 10 on", () => {
    expect(formatDiskBytes(0)).toBe("0 B");
    expect(formatDiskBytes(512)).toBe("512 B");
    expect(formatDiskBytes(1536)).toBe("1.5 KB");
    expect(formatDiskBytes(4.5 * MB)).toBe("4.5 MB");
    expect(formatDiskBytes(18 * GB)).toBe("18 GB");
    expect(formatDiskBytes(300 * GB)).toBe("300 GB");
    expect(formatDiskBytes(9.97 * GB)).toBe("10 GB");
    expect(formatDiskBytes(2 * 1024 * GB)).toBe("2.0 TB");
  });

  it("never prints a negative or a NaN", () => {
    expect(formatDiskBytes(-5)).toBe("0 B");
    expect(formatDiskBytes(Number.NaN)).toBe("0 B");
  });
});
