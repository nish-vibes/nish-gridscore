import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
// @ts-expect-error plain JS module without types
import { buildCss } from "../../../../../scripts/gen-tokens.mjs";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8").replace(/\r\n/g, "\n");

describe("JAMM Lux tokens", () => {
  it("tokens.css is up to date with the JSON", () => {
    const css = buildCss(JSON.parse(read("./jamm-lux.tokens.json")));
    expect(read("./tokens.css")).toBe(css);
  });

  it("resolves every reference", () => {
    const css = read("./tokens.css");
    expect(css).not.toMatch(/\{[\w-]+\}/);
    expect(css).toContain("--accent: #FE8B48;");
    expect(css).toContain("--surface-base: #0D0D0D;");
  });
});
