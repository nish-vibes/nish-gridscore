import { describe, expect, it } from "vitest";
import { describeStatus, formatRate, groupDevices } from "./engine";

describe("engine helpers", () => {
  it("formats sample rates", () => {
    expect(formatRate(48000)).toBe("48 kHz");
    expect(formatRate(44100)).toBe("44.1 kHz");
  });

  it("describes the status", () => {
    expect(describeStatus(null, null)).toBe("Engine: no connection");
    expect(describeStatus({ state: "running", detail: null, starts: 1 }, null)).toBe("Engine ready");
    expect(
      describeStatus({ state: "running", detail: null, starts: 1 }, { driver: "ASIO", device: "RME", sampleRate: 48000, bufferSize: 128 }),
    ).toBe("ASIO · 48 kHz · 128 samples");
    expect(describeStatus({ state: "failed", detail: "x", starts: 4 }, null)).toContain("failures");
  });

  it("groups devices with ASIO first", () => {
    const groups = groupDevices([
      { driver: "Windows Audio", name: "Speakers" },
      { driver: "ASIO", name: "RME" },
      { driver: "Windows Audio", name: "Headphones" },
    ]);
    expect(groups.map(([d]) => d)).toEqual(["ASIO", "Windows Audio"]);
    expect(groups[1][1].map((d) => d.name)).toEqual(["Speakers", "Headphones"]);
  });
});
