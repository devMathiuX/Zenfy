import { describe, expect, it } from "vitest";
import { avatarFor } from "./avatar";

describe("avatarFor", () => {
  it("is deterministic and differs between devices", () => {
    expect(avatarFor("abcd")).toEqual(avatarFor("abcd"));
    expect(avatarFor("abcd")).not.toEqual(avatarFor("abce"));
  });
});
